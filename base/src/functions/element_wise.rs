//! Arrays in the arguments that take a single value.
//!
//! When a function gets an array where it expects one value, Excel calls it once
//! for each element and gives an array with the results:
//!
//! * `COUNTIF(A1:A9,{"x","y"})` is `{COUNTIF(A1:A9,"x"),COUNTIF(A1:A9,"y")}`
//! * `LARGE(A1:A9,{1,2,3})` are the three largest numbers
//! * `ROUND(A1:A3,{0;1;2})` rounds each cell to its own number of digits
//!
//! The arrays are combined as in `A1:A3+{0;1;2}`: an array with one row or
//! column is repeated and what goes beyond the end of an array is `#N/A`.
//!
//! OFFSET, INDIRECT and INDEX with an array give an array of references. Only a
//! function that takes references can use them, and it is called once for each
//! reference: `SUBTOTAL(3,OFFSET(A1,{0;1;2},0))` or
//! `SUMIF(INDIRECT({"Jan","Feb"}&"!A:A"),"x")`.
//!
//! Which arguments take a single value is in
//! [`single_value_arguments`](crate::expressions::parser::static_analysis::single_value_arguments).
//! The functions that are not there work with arrays on their own.

use crate::{
    arithmetic::bcast_idx,
    calc_result::CalcResult,
    cast::{calc_result_to_array_node, chosen_element},
    expressions::{
        parser::{
            static_analysis::{
                gives_reference, reference_arguments, run_static_analysis_on_node,
                single_value_arguments, takes_first_cell, StaticResult,
            },
            ArrayNode, Node,
        },
        token::Error,
        types::CellReferenceIndex,
    },
    functions::Function,
    model::Model,
};

/// An argument of a function that is called once for each element.
enum Argument<'n> {
    /// The same for all the elements
    Fixed(&'n Node),
    /// The value of an argument that was worked out and is not an array
    Value(Node),
    /// An array and, if it comes from a range, its top left cell
    Array(Vec<Vec<ArrayNode>>, Option<CellReferenceIndex>),
    /// A call to a function that gives a reference, one for each element
    Reference(&'n Function, Vec<Argument<'n>>),
}

impl Argument<'_> {
    fn dimensions(&self) -> (usize, usize) {
        match self {
            Argument::Fixed(_) | Argument::Value(_) => (1, 1),
            Argument::Array(array, _) => (array.len(), array.first().map_or(0, Vec::len)),
            Argument::Reference(_, args) => dimensions(args),
        }
    }

    /// The node of an element. `None` beyond the end of the array.
    fn element(&self, row: usize, column: usize) -> Option<Node> {
        match self {
            Argument::Fixed(node) => Some((*node).clone()),
            Argument::Value(node) => Some(node.clone()),
            Argument::Array(array, origin) => {
                let i = bcast_idx(array.len(), row)?;
                let values = array.get(i)?;
                let j = bcast_idx(values.len(), column)?;
                let node = match values.get(j)? {
                    ArrayNode::Number(f) => Node::NumberKind(*f),
                    ArrayNode::Boolean(b) => Node::BooleanKind(*b),
                    ArrayNode::String(s) => string_node(s),
                    ArrayNode::Error(error) => Node::ErrorKind(error.clone()),
                    ArrayNode::Empty => match origin {
                        // An empty cell is not the same as an empty argument
                        Some(origin) => reference_node(CellReferenceIndex {
                            sheet: origin.sheet,
                            row: origin.row + i as i32,
                            column: origin.column + j as i32,
                        }),
                        None => Node::EmptyArgKind,
                    },
                };
                Some(node)
            }
            Argument::Reference(kind, args) => Some(Node::FunctionKind {
                kind: (*kind).clone(),
                args: elements(args, row, column)?,
            }),
        }
    }

    /// Whether an element comes only from empty cells. All of them give the same.
    fn is_empty(&self, row: usize, column: usize) -> bool {
        match self {
            Argument::Fixed(_) | Argument::Value(_) => true,
            Argument::Array(array, _) => bcast_idx(array.len(), row)
                .and_then(|i| array.get(i))
                .and_then(|values| values.get(bcast_idx(values.len(), column)?))
                .is_some_and(|value| matches!(value, ArrayNode::Empty)),
            Argument::Reference(..) => false,
        }
    }
}

fn dimensions(args: &[Argument]) -> (usize, usize) {
    args.iter()
        .map(Argument::dimensions)
        .fold((1, 1), |a, b| (a.0.max(b.0), a.1.max(b.1)))
}

fn elements(args: &[Argument], row: usize, column: usize) -> Option<Vec<Node>> {
    args.iter().map(|arg| arg.element(row, column)).collect()
}

/// In a string node the quotes are doubled, as in the formula
fn string_node(text: &str) -> Node {
    Node::StringKind(text.replace('"', "\"\""))
}

fn reference_node(cell: CellReferenceIndex) -> Node {
    Node::ReferenceKind {
        sheet_name: None,
        sheet_index: cell.sheet,
        absolute_row: true,
        absolute_column: true,
        row: cell.row,
        column: cell.column,
    }
}

impl<'a> Model<'a> {
    /// Calls the function once for each element if there is an array in an
    /// argument that takes a single value. Gives `None` if there is not.
    pub(crate) fn evaluate_element_wise(
        &mut self,
        kind: &Function,
        args: &[Node],
        cell: CellReferenceIndex,
    ) -> Option<CalcResult> {
        if !self.takes_arrays(kind, args) {
            return None;
        }
        let arguments = self.evaluate_arguments(kind, args, cell);
        let (rows, columns) = dimensions(&arguments);
        if rows == 1 && columns == 1 {
            let args = elements(&arguments, 0, 0)?;
            return Some(self.call_function(kind, &args, cell));
        }
        let mut result = Vec::with_capacity(rows);
        // Whole columns are mostly empty cells
        let mut of_empty_cells: Option<ArrayNode> = None;
        for row in 0..rows {
            let mut values = Vec::with_capacity(columns);
            for column in 0..columns {
                let is_empty = arguments.iter().all(|arg| arg.is_empty(row, column));
                if let (true, Some(value)) = (is_empty, &of_empty_cells) {
                    values.push(value.clone());
                    continue;
                }
                let value = match elements(&arguments, row, column) {
                    Some(args) => {
                        let value = self.call_function(kind, &args, cell);
                        let value = self.first_value(value);
                        match kind {
                            Function::Ifs | Function::Switch => chosen_element(value),
                            _ => value,
                        }
                    }
                    None => ArrayNode::Error(Error::NA),
                };
                if is_empty {
                    of_empty_cells = Some(value.clone());
                }
                values.push(value);
            }
            result.push(values);
        }
        Some(CalcResult::Array(result))
    }

    /// Whether some argument that takes a single value may be an array. It is
    /// cheap: nothing is evaluated.
    fn takes_arrays(&self, kind: &Function, args: &[Node]) -> bool {
        let single = single_value_arguments(kind, args);
        let references = reference_arguments(kind);
        if single == 0 && references == 0 {
            return false;
        }
        args.iter().enumerate().any(|(index, arg)| {
            let bit = 1u64.checked_shl(index as u32).unwrap_or(0);
            match arg {
                Node::FunctionKind { kind, args }
                    if references & bit != 0
                        && gives_reference(kind)
                        && self.takes_arrays(kind, args) =>
                {
                    true
                }
                _ => single & bit != 0 && self.may_be_array(kind, arg),
            }
        })
    }

    fn may_be_array(&self, kind: &Function, node: &Node) -> bool {
        match run_static_analysis_on_node(node) {
            StaticResult::Array(..) | StaticResult::Range(..) => true,
            // These two do not evaluate all their arguments, and in a recursive
            // LAMBDA one of them may never end
            StaticResult::Unknown => !matches!(kind, Function::Ifs | Function::Switch),
            StaticResult::Scalar => {
                !self.variable_stack.is_empty() && self.has_array_variable(node)
            }
        }
    }

    /// Whether the value of a node depends on a variable that holds an array
    fn has_array_variable(&self, node: &Node) -> bool {
        match node {
            Node::NamedVariableKind { id: Some(id), .. } => matches!(
                self.variable_stack.get(&(*id as usize)),
                Some(CalcResult::Array(_) | CalcResult::Range { .. })
            ),
            Node::UnaryKind { right, .. } => self.has_array_variable(right),
            Node::OpConcatenateKind { left, right }
            | Node::OpSumKind { left, right, .. }
            | Node::OpProductKind { left, right, .. }
            | Node::OpPowerKind { left, right, .. }
            | Node::CompareKind { left, right, .. } => {
                self.has_array_variable(left) || self.has_array_variable(right)
            }
            Node::FunctionKind { args, .. } => args.iter().any(|arg| self.has_array_variable(arg)),
            _ => false,
        }
    }

    fn evaluate_arguments<'n>(
        &mut self,
        kind: &Function,
        args: &'n [Node],
        cell: CellReferenceIndex,
    ) -> Vec<Argument<'n>> {
        let single = single_value_arguments(kind, args);
        let references = reference_arguments(kind);
        args.iter()
            .enumerate()
            .map(|(index, arg)| {
                let bit = 1u64.checked_shl(index as u32).unwrap_or(0);
                match arg {
                    Node::FunctionKind { kind, args }
                        if references & bit != 0
                            && gives_reference(kind)
                            && self.takes_arrays(kind, args) =>
                    {
                        Argument::Reference(kind, self.evaluate_arguments(kind, args, cell))
                    }
                    _ if single & bit != 0 && self.may_be_array(kind, arg) => {
                        self.evaluate_argument(kind, arg, cell)
                    }
                    _ => Argument::Fixed(arg),
                }
            })
            .collect()
    }

    fn evaluate_argument<'n>(
        &mut self,
        kind: &Function,
        node: &'n Node,
        cell: CellReferenceIndex,
    ) -> Argument<'n> {
        match self.evaluate_node_in_context(node, cell) {
            CalcResult::Range { left, right } if left.sheet == right.sheet => {
                if left == right || takes_first_cell(kind) {
                    Argument::Value(reference_node(left))
                } else {
                    Argument::Array(self.evaluate_range(left, right), Some(left))
                }
            }
            CalcResult::Array(array) => Argument::Array(array, None),
            CalcResult::Number(f) => Argument::Value(Node::NumberKind(f)),
            CalcResult::Boolean(b) => Argument::Value(Node::BooleanKind(b)),
            CalcResult::String(s) => Argument::Value(string_node(&s)),
            CalcResult::Error { error, .. } => Argument::Value(Node::ErrorKind(error)),
            CalcResult::EmptyArg => Argument::Value(Node::EmptyArgKind),
            // There is no node for these, the function evaluates it again
            CalcResult::EmptyCell
            | CalcResult::Range { .. }
            | CalcResult::Lambda(_)
            | CalcResult::Union(_) => Argument::Fixed(node),
        }
    }

    /// An element of an array holds one value: the first one if there are more.
    fn first_value(&mut self, value: CalcResult) -> ArrayNode {
        match value {
            CalcResult::Range { left, .. } => calc_result_to_array_node(self.evaluate_cell(left)),
            CalcResult::Array(array) => array
                .into_iter()
                .next()
                .and_then(|row| row.into_iter().next())
                .unwrap_or(ArrayNode::Error(Error::CALC)),
            other => calc_result_to_array_node(other),
        }
    }
}
