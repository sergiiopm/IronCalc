use std::collections::{HashMap, HashSet};

use crate::calc_result::CalcResult;
use crate::cell::CellValue;
use crate::evaluation::Evaluation;
use crate::expressions::parser::{ArrayNode, Node};
use crate::expressions::token::Error;
use crate::expressions::types::{CellReferenceIndex, CellReferenceRC};
use crate::functions::Function;
use crate::model::{Model, ParsedDefinedName};
use crate::types::{ArrayKind, Cell, Table};
use crate::UserModel;

/// What a formula that is not in a cell gives: the one of a data validation,
/// for instance. See [`Model::evaluate_formula_at`].
#[derive(Debug, PartialEq)]
pub enum FormulaValue {
    Value(CellValue),
    Error(Error),
    /// A reference, to one cell or to several. The left one is the top left.
    Reference {
        left: CellReferenceIndex,
        right: CellReferenceIndex,
    },
    Array(Vec<Vec<FormulaValue>>),
}

impl From<&ArrayNode> for FormulaValue {
    fn from(node: &ArrayNode) -> Self {
        match node {
            ArrayNode::Boolean(value) => FormulaValue::Value(CellValue::Boolean(*value)),
            ArrayNode::Number(value) => FormulaValue::Value(CellValue::Number(*value)),
            ArrayNode::String(value) => FormulaValue::Value(CellValue::String(value.clone())),
            ArrayNode::Error(error) => FormulaValue::Error(error.clone()),
            ArrayNode::Empty => FormulaValue::Value(CellValue::None),
        }
    }
}

impl From<CalcResult> for FormulaValue {
    fn from(result: CalcResult) -> Self {
        match result {
            CalcResult::String(value) => FormulaValue::Value(CellValue::String(value)),
            CalcResult::Number(value) => FormulaValue::Value(CellValue::Number(value)),
            CalcResult::Boolean(value) => FormulaValue::Value(CellValue::Boolean(value)),
            CalcResult::Error { error, .. } => FormulaValue::Error(error),
            CalcResult::Range { left, right } => FormulaValue::Reference { left, right },
            CalcResult::Array(rows) => FormulaValue::Array(
                rows.iter()
                    .map(|row| row.iter().map(FormulaValue::from).collect())
                    .collect(),
            ),
            CalcResult::EmptyCell | CalcResult::EmptyArg => FormulaValue::Value(CellValue::None),
            CalcResult::Union(_) => FormulaValue::Error(Error::VALUE),
            CalcResult::Lambda(_) => FormulaValue::Error(Error::CALC),
        }
    }
}

impl Model<'_> {
    /// Evaluates a formula that is not in a cell, as if it were in `cell`.
    ///
    /// The formula is in English, with or without the equal sign, and its
    /// relative references are the ones of a formula in `written_in`: the
    /// formula of a rule for a range is written in its first cell. The
    /// workbook has to be evaluated.
    ///
    /// Errors when the formula cannot be read, or if a sheet does not exist.
    ///
    /// # Examples
    ///
    /// ```rust
    /// # use ironcalc_base::Model;
    /// # use ironcalc_base::cell::CellValue;
    /// # use ironcalc_base::expressions::types::CellReferenceIndex;
    /// # use ironcalc_base::FormulaValue;
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let mut model = Model::new_empty("model", "en", "UTC", "en")?;
    /// model.set_user_input(0, 2, 1, "7".to_string())?;
    /// model.evaluate();
    /// let written_in = CellReferenceIndex { sheet: 0, row: 1, column: 1 };
    /// let cell = CellReferenceIndex { sheet: 0, row: 2, column: 1 };
    /// let value = model.evaluate_formula_at("A1*2", written_in, cell)?;
    /// assert_eq!(value, FormulaValue::Value(CellValue::Number(14.0)));
    /// # Ok(())
    /// # }
    /// ```
    pub fn evaluate_formula_at(
        &mut self,
        formula: &str,
        written_in: CellReferenceIndex,
        cell: CellReferenceIndex,
    ) -> Result<FormulaValue, String> {
        let node = self.parse_formula_at(formula, written_in, cell)?;
        Ok(self.formula_value(&node, cell))
    }

    /// The same as [`Model::evaluate_formula_at`], as if `input` had been
    /// typed in `cell` first.
    ///
    /// Nothing is typed in this model. If the formula does not depend on the
    /// cell there is nothing else to do; otherwise a copy of the workbook
    /// takes the input, and only what the formula needs is evaluated in it.
    ///
    /// A reference to a single cell is given as its value, because the cell
    /// of this model may have another one.
    pub fn evaluate_formula_with_input(
        &mut self,
        formula: &str,
        written_in: CellReferenceIndex,
        cell: CellReferenceIndex,
        input: &str,
    ) -> Result<FormulaValue, String> {
        let node = self.parse_formula_at(formula, written_in, cell)?;
        // The array of a formula may take cells that the other one reads
        let is_formula = input.starts_with(['=', '+', '-']);
        if !self.depends_on(&node, cell, is_formula) {
            return Ok(self.formula_value_or_cell(&node, cell));
        }
        let mut copy = self.copy_to_try();
        copy.set_user_input(cell.sheet, cell.row, cell.column, input.to_string())?;
        // Arrays that spill over other cells need the order of an evaluation;
        // everything else is worked out when it is read.
        let spills = copy.workbook.worksheets.iter().any(|worksheet| {
            worksheet.sheet_data.cells().any(|(_, _, cell)| {
                matches!(
                    cell.as_ref(),
                    Cell::ArrayFormula {
                        kind: ArrayKind::Dynamic,
                        ..
                    }
                )
            })
        });
        if spills {
            copy.evaluate();
        }
        Ok(copy.formula_value_or_cell(&node, cell))
    }

    fn parse_formula_at(
        &mut self,
        formula: &str,
        written_in: CellReferenceIndex,
        cell: CellReferenceIndex,
    ) -> Result<Node, String> {
        self.workbook.worksheet(cell.sheet)?;
        let context = CellReferenceRC {
            sheet: self.workbook.worksheet(written_in.sheet)?.get_name(),
            row: written_in.row,
            column: written_in.column,
        };
        let formula = formula.trim();
        let body = formula.strip_prefix('=').unwrap_or(formula);
        match self.parse_internal_formula(body, &context) {
            Node::ParseErrorKind(_) => Err(format!("Invalid formula: '{formula}'")),
            node => Ok(node),
        }
    }

    fn formula_value(&mut self, node: &Node, cell: CellReferenceIndex) -> FormulaValue {
        match self.evaluate_node_with_reference(node, cell) {
            range @ CalcResult::Range { .. } => range.into(),
            _ => self.evaluate_formula_node(node, cell).into(),
        }
    }

    fn formula_value_or_cell(&mut self, node: &Node, cell: CellReferenceIndex) -> FormulaValue {
        match self.formula_value(node, cell) {
            FormulaValue::Reference { left, right } if left == right => {
                self.evaluate_cell(left).into()
            }
            value => value,
        }
    }

    /// Another model with the same workbook, where nothing is evaluated yet.
    fn copy_to_try(&self) -> Self {
        let evaluation = Evaluation {
            max_depth: self.evaluation.max_depth,
            max_stack: self.evaluation.max_stack,
            ..Evaluation::default()
        };
        Model {
            workbook: self.workbook.clone(),
            parsed_formulas: self.parsed_formulas.clone(),
            parsed_defined_names: self.parsed_defined_names.clone(),
            parsed_named_functions: self.parsed_named_functions.clone(),
            shared_strings: self.shared_strings.clone(),
            parser: self.parser.clone(),
            locale: self.locale,
            language: self.language,
            tz: self.tz.clone(),
            variable_stack: HashMap::new(),
            last_variable_id: 0,
            lambdas: HashMap::new(),
            last_lambda_id: 0,
            evaluation,
            cf_cache: HashMap::new(),
            links: HashMap::new(),
            shared_formula_lookup: Vec::new(),
        }
    }

    /// Whether a formula in `target` reads that cell, by itself or through
    /// other formulas. When it cannot be known without evaluating, it does.
    ///
    /// With `any_cell`, reading any cell is enough.
    fn depends_on(&self, node: &Node, target: CellReferenceIndex, any_cell: bool) -> bool {
        let mut seen = HashSet::new();
        let mut areas = Vec::new();
        if !self.read_areas(node, target, &mut areas) || (any_cell && !areas.is_empty()) {
            return true;
        }
        while let Some((left, right)) = areas.pop() {
            let inside = left.sheet == target.sheet
                && (left.row..=right.row).contains(&target.row)
                && (left.column..=right.column).contains(&target.column);
            if inside {
                return true;
            }
            let Ok(worksheet) = self.workbook.worksheet(left.sheet) else {
                continue;
            };
            let mut formulas = Vec::new();
            // What is typed can be in the way of an array that spills
            let mut spills = false;
            let mut add = |row: i32, column: i32, cell: &Cell| match cell {
                Cell::CellFormula { f, .. } => formulas.push((row, column, *f)),
                Cell::ArrayFormula { .. } | Cell::SpillCell { .. } => spills = true,
                _ => {}
            };
            if left.row == right.row && left.column == right.column {
                if let Some(cell) = worksheet.cell(left.row, left.column) {
                    add(left.row, left.column, &cell);
                }
            } else {
                for (row, column, cell) in worksheet.sheet_data.cells() {
                    if row > right.row {
                        break;
                    }
                    if row >= left.row && (left.column..=right.column).contains(&column) {
                        add(row, column, &cell);
                    }
                }
            }
            if spills {
                return true;
            }
            for (row, column, f) in formulas {
                if !seen.insert((left.sheet, row, column)) {
                    continue;
                }
                let here = CellReferenceIndex {
                    sheet: left.sheet,
                    row,
                    column,
                };
                let formula = self
                    .parsed_formulas
                    .get(left.sheet as usize)
                    .and_then(|formulas| formulas.get(f as usize));
                match formula {
                    Some((node, _)) if self.read_areas(node, here, &mut areas) => {}
                    _ => return true,
                }
            }
        }
        false
    }

    /// Adds the areas that a formula in `cell` names. `false` if it can read
    /// others.
    fn read_areas(
        &self,
        node: &Node,
        cell: CellReferenceIndex,
        areas: &mut Vec<(CellReferenceIndex, CellReferenceIndex)>,
    ) -> bool {
        let place = |sheet: u32, row: (i32, bool), column: (i32, bool)| CellReferenceIndex {
            sheet,
            row: if row.1 { row.0 } else { row.0 + cell.row },
            column: if column.1 {
                column.0
            } else {
                column.0 + cell.column
            },
        };
        let mut all = |nodes: &[&Node]| {
            nodes
                .iter()
                .all(|node| self.read_areas(node, cell, &mut *areas))
        };
        match node {
            Node::BooleanKind(_)
            | Node::NumberKind(_)
            | Node::StringKind(_)
            | Node::ArrayKind(_)
            | Node::ErrorKind(_)
            | Node::ParseErrorKind(_)
            | Node::WrongReferenceKind { .. }
            | Node::WrongRangeKind { .. }
            | Node::EmptyArgKind => true,
            Node::ReferenceKind {
                sheet_index,
                absolute_row,
                absolute_column,
                row,
                column,
                ..
            } => {
                let at = place(
                    *sheet_index,
                    (*row, *absolute_row),
                    (*column, *absolute_column),
                );
                areas.push((at, at));
                true
            }
            Node::RangeKind {
                sheet_index,
                absolute_row1,
                absolute_column1,
                row1,
                column1,
                absolute_row2,
                absolute_column2,
                row2,
                column2,
                ..
            } => {
                let a = place(
                    *sheet_index,
                    (*row1, *absolute_row1),
                    (*column1, *absolute_column1),
                );
                let b = place(
                    *sheet_index,
                    (*row2, *absolute_row2),
                    (*column2, *absolute_column2),
                );
                areas.push((
                    CellReferenceIndex {
                        sheet: a.sheet,
                        row: a.row.min(b.row),
                        column: a.column.min(b.column),
                    },
                    CellReferenceIndex {
                        sheet: a.sheet,
                        row: a.row.max(b.row),
                        column: a.column.max(b.column),
                    },
                ));
                true
            }
            Node::DefinedNameKind { name, scope, .. } => {
                match self.get_parsed_defined_name(name, *scope) {
                    Ok(Some(ParsedDefinedName::CellReference(at))) => {
                        areas.push((at, at));
                        true
                    }
                    Ok(Some(ParsedDefinedName::RangeReference(range))) => {
                        areas.push((range.left, range.right));
                        true
                    }
                    // A name can be in its own formula
                    _ => false,
                }
            }
            Node::OpConcatenateKind { left, right }
            | Node::OpSumKind { left, right, .. }
            | Node::OpProductKind { left, right, .. }
            | Node::OpPowerKind { left, right }
            | Node::OpIntersectKind { left, right }
            | Node::CompareKind { left, right, .. } => all(&[left.as_ref(), right.as_ref()]),
            Node::UnaryKind { right, .. } => all(&[right.as_ref()]),
            Node::ImplicitIntersection { child, .. } => all(&[child.as_ref()]),
            Node::OpUnionKind(nodes) => all(&nodes.iter().collect::<Vec<_>>()),
            Node::FunctionKind { kind, args } => {
                !matches!(
                    kind,
                    Function::Offset
                        | Function::Indirect
                        | Function::Sumif
                        | Function::Averageif
                        | Function::Cell
                        | Function::Let
                ) && all(&args.iter().collect::<Vec<_>>())
            }
            // The cells between two references, those of an array, and what a
            // LAMBDA may be given
            Node::OpRangeKind { .. }
            | Node::SpillRangeOperator { .. }
            | Node::TableNameKind(_)
            | Node::NamedVariableKind { .. }
            | Node::NamedFunctionKind { .. }
            | Node::LambdaDefKind { .. }
            | Node::LambdaCallKind { .. } => false,
        }
    }

    /// Says which tables there are, by their names. The formulas of the cells
    /// that name a table stay as they are, because they keep its cells; the
    /// defined names and what is worked out while evaluating, like
    /// `INDIRECT("Table1")`, take the new ones.
    pub fn set_tables(&mut self, tables: HashMap<String, Table>) {
        self.parser.set_tables(tables.clone());
        self.workbook.tables = tables;
        self.parse_defined_names();
    }
}

impl UserModel<'_> {
    /// See [`Model::evaluate_formula_at`].
    pub fn evaluate_formula_at(
        &mut self,
        formula: &str,
        written_in: CellReferenceIndex,
        cell: CellReferenceIndex,
    ) -> Result<FormulaValue, String> {
        self.model.evaluate_formula_at(formula, written_in, cell)
    }

    /// See [`Model::evaluate_formula_with_input`].
    pub fn evaluate_formula_with_input(
        &mut self,
        formula: &str,
        written_in: CellReferenceIndex,
        cell: CellReferenceIndex,
        input: &str,
    ) -> Result<FormulaValue, String> {
        self.model
            .evaluate_formula_with_input(formula, written_in, cell, input)
    }

    /// See [`Model::set_tables`]. It is not part of what can be undone.
    pub fn set_tables(&mut self, tables: HashMap<String, Table>) {
        self.model.set_tables(tables);
    }
}
