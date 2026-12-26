use std::sync::Arc;

use crate::constants::{LAST_COLUMN, LAST_ROW};
use crate::evaluation::Seen;
use crate::expressions::types::CellReferenceIndex;
use crate::functions::read_area::ReadArea;
use crate::functions::util::{build_criteria, criteria_candidates};
use crate::locale::Locale;
use crate::types::DateSystem;
use crate::{
    calc_result::{CalcResult, Range},
    expressions::parser::Node,
    expressions::token::Error,
    model::Model,
};

/// A criterion ready to be used.
pub(crate) struct Criterion<'c> {
    value: &'c CalcResult,
    locale: &'c Locale,
    date_system: DateSystem,
    /// What `build_criteria` returns
    is_met: Box<dyn Fn(&CalcResult) -> bool + 'c>,
}

impl<'c> Criterion<'c> {
    fn new(value: &'c CalcResult, locale: &'c Locale, date_system: DateSystem) -> Self {
        Criterion {
            value,
            locale,
            date_system,
            is_met: build_criteria(value, locale, date_system),
        }
    }
}

/// All the ranges of COUNTIFS, SUMIFS, and so on must have the same size.
fn have_same_size(
    first: &Range,
    ranges: &[Range],
    cell: CellReferenceIndex,
) -> Result<(), CalcResult> {
    let size = |range: &Range| {
        (
            range.right.row - range.left.row,
            range.right.column - range.left.column,
        )
    };
    if ranges.iter().all(|range| size(range) == size(first)) {
        return Ok(());
    }
    Err(CalcResult::new_error(
        Error::VALUE,
        cell,
        "The ranges have different sizes".to_string(),
    ))
}

/// The cell in a position of an area that starts in `left`, counting row by row.
fn cell_at(left: CellReferenceIndex, columns: i32, at: usize) -> CellReferenceIndex {
    CellReferenceIndex {
        sheet: left.sheet,
        row: left.row + (at / columns as usize) as i32,
        column: left.column + (at % columns as usize) as i32,
    }
}

impl<'a> Model<'a> {
    pub(crate) fn fn_countif(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        if args.len() == 2 {
            let arguments = vec![args[0].clone(), args[1].clone()];
            self.fn_countifs(&arguments, cell)
        } else {
            CalcResult::new_args_number_error(cell)
        }
    }

    /// AVERAGEIF(criteria_range, criteria, [average_range])
    /// if average_rage is missing then criteria_range will be used
    pub(crate) fn fn_averageif(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        let (criteria_range, criteria, average_range) = match args.len() {
            2 => (&args[0], &args[1], &args[0]),
            3 => (&args[0], &args[1], &args[2]),
            _ => return CalcResult::new_args_number_error(cell),
        };
        let (criteria_range, average_range) =
            match self.if_ranges(criteria_range, average_range, cell) {
                Ok(ranges) => ranges,
                Err(e) => return e,
            };
        let criterion = self.evaluate_node_in_context(criteria, cell);
        let fn_criteria = [Criterion::new(&criterion, self.locale, self.date_system())];
        let mut total = 0.0;
        let mut count = 0.0;
        if let Err(e) = self.run_ifs(
            &average_range,
            std::slice::from_ref(&criteria_range),
            &fn_criteria,
            cell,
            |value| {
                total += value;
                count += 1.0;
            },
        ) {
            return e;
        }
        if count == 0.0 {
            return CalcResult::Error {
                error: Error::DIV,
                origin: cell,
                message: "division by 0".to_string(),
            };
        }
        CalcResult::Number(total / count)
    }

    // FIXME: This function shares a lot of code with apply_ifs. Can we merge them?
    pub(crate) fn fn_countifs(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        let args_count = args.len();
        if args_count < 2 || !args_count.is_multiple_of(2) {
            return CalcResult::new_args_number_error(cell);
        }

        let case_count = args_count / 2;
        // NB: this is a beautiful example of the borrow checker
        // The order of these two definitions cannot be swapped.
        let mut criteria = Vec::new();
        let mut fn_criteria = Vec::new();
        let ranges = &mut Vec::new();
        for case_index in 0..case_count {
            let criterion = self.evaluate_node_in_context(&args[case_index * 2 + 1], cell);
            criteria.push(criterion);
            // NB: We cannot do:
            // fn_criteria.push(build_criteria(&criterion));
            // because criterion doesn't live long enough
            match self.node_to_range(&args[case_index * 2], cell) {
                Ok(range) => ranges.push(range),
                Err(e) => return e,
            }
        }
        if let Err(e) = have_same_size(&ranges[0], ranges, cell) {
            return e;
        }
        for criterion in criteria.iter() {
            fn_criteria.push(Criterion::new(criterion, self.locale, self.date_system()));
        }

        let mut total = 0.0;
        let first_range = &ranges[0];
        let left_row = first_range.left.row;
        let left_column = first_range.left.column;
        let right_row = first_range.right.row;
        let right_column = first_range.right.column;

        // The ranges can be on different sheets: past the used area of all of
        // them, every cell of every range is empty.
        let mut max_row = 0;
        let mut max_column = 0;
        for range in ranges.iter() {
            let (row, column) = match self.used_area(range.left.sheet) {
                Ok(area) => area,
                Err(message) => return CalcResult::new_error(Error::ERROR, cell, message),
            };
            max_row = max_row.max(row);
            max_column = max_column.max(column);
        }

        let open_row = left_row == 1 && right_row == LAST_ROW;
        let open_column = left_column == 1 && right_column == LAST_COLUMN;

        // The cells beyond the used area are taken as empty without being
        // read; every range depends on them, so they go on record first.
        for range in ranges.iter() {
            let sheet = range.left.sheet;
            let (top, left) = (range.left.row, range.left.column);
            let (bottom, right) = (range.right.row, range.right.column);
            if open_row {
                let first_skipped = top + (max_row + 1 - left_row);
                self.record_seen_empty_range(sheet, first_skipped, left, bottom, right);
            }
            if open_column {
                let first_skipped = left + (max_column + 1 - left_column);
                let last_walked_row = if open_row {
                    top + (max_row - left_row)
                } else {
                    bottom
                };
                self.record_seen_empty_range(sheet, top, first_skipped, last_walked_row, right);
            }
        }

        // The cells that are walked, and the ones beyond the used area, that are
        // all empty: they are looked at only once.
        let last_row = if open_row { max_row } else { right_row };
        let last_column = if open_column {
            max_column
        } else {
            right_column
        };
        let size = (last_row - left_row + 1, last_column - left_column + 1);
        if let Err(e) = self.walk_ifs(ranges, &fn_criteria, size, |_, _| {
            total += 1.0;
            Ok(())
        }) {
            return e;
        }
        let is_met_by_empty = |criterion: &Criterion| (criterion.is_met)(&CalcResult::EmptyCell);
        if (open_row || open_column) && fn_criteria.iter().all(is_met_by_empty) {
            let rows = (right_row - left_row + 1) as f64;
            let columns = (right_column - left_column + 1) as f64;
            total += rows * columns - size.0 as f64 * size.1 as f64;
        }
        CalcResult::Number(total)
    }

    pub(crate) fn apply_ifs<F>(
        &mut self,
        args: &[Node],
        cell: CellReferenceIndex,
        apply: F,
    ) -> Result<(), CalcResult>
    where
        F: FnMut(f64),
    {
        let args_count = args.len();
        if args_count < 3 || args_count.is_multiple_of(2) {
            return Err(CalcResult::new_args_number_error(cell));
        }
        let sum_range = self.node_to_range(&args[0], cell)?;

        let case_count = (args_count - 1) / 2;
        // NB: this is a beautiful example of the borrow checker
        // The order of these two definitions cannot be swapped.
        let mut criteria = Vec::new();
        let mut fn_criteria = Vec::new();
        let ranges = &mut Vec::new();
        for case_index in 1..=case_count {
            let criterion = self.evaluate_node_in_context(&args[case_index * 2], cell);
            // NB: criterion might be an error. That's ok
            criteria.push(criterion);
            // NB: We cannot do:
            // fn_criteria.push(build_criteria(&criterion));
            // because criterion doesn't live long enough
            ranges.push(self.node_to_range(&args[case_index * 2 - 1], cell)?);
        }
        have_same_size(&sum_range, ranges, cell)?;
        for criterion in criteria.iter() {
            fn_criteria.push(Criterion::new(criterion, self.locale, self.date_system()));
        }

        self.run_ifs(&sum_range, ranges.as_slice(), &fn_criteria, cell, apply)
    }

    /// Walks `sum_range` and applies `apply` to every numeric cell whose parallel
    /// cell in each criteria range satisfies the matching criterion. `ranges` and
    /// `fn_criteria` are parallel (one criteria range and one predicate per case).
    ///
    /// Shared by [`Model::apply_ifs`], SUMIF and AVERAGEIF.
    pub(crate) fn run_ifs<F>(
        &mut self,
        sum_range: &Range,
        ranges: &[Range],
        fn_criteria: &[Criterion<'_>],
        cell: CellReferenceIndex,
        mut apply: F,
    ) -> Result<(), CalcResult>
    where
        F: FnMut(f64),
    {
        let left_row = sum_range.left.row;
        let left_column = sum_range.left.column;
        let mut right_row = sum_range.right.row;
        let mut right_column = sum_range.right.column;

        // A range that reaches the last row or column is clipped wherever it
        // starts: SUMIF over a whole column moves its range of values to end
        // there, and the cells past the used area are empty all the same.
        let clip_row = if right_row == LAST_ROW { 1 } else { left_row };
        let clip_column = if right_column == LAST_COLUMN {
            1
        } else {
            left_column
        };
        match self.clip_to_used_area(
            sum_range.left.sheet,
            clip_row,
            clip_column,
            right_row,
            right_column,
        ) {
            Ok((r, c)) => {
                right_row = r;
                right_column = c;
            }
            Err(message) => return Err(CalcResult::new_error(Error::ERROR, cell, message)),
        }

        let size = (right_row - left_row + 1, right_column - left_column + 1);
        let last = CellReferenceIndex {
            sheet: sum_range.left.sheet,
            row: right_row,
            column: right_column,
        };
        let values = self.read_again(sum_range.left, last, false);
        self.walk_ifs(ranges, fn_criteria, size, |model, at| {
            let v = model.value_at(&values, sum_range.left, size.1, at);
            match v {
                CalcResult::Number(n) => apply(n),
                CalcResult::Error { .. } => return Err(v),
                _ => {}
            }
            Ok(())
        })
    }

    /// Goes, row by row, through the cells of an area of `size` (rows and columns)
    /// and calls `on_match` with the position of the ones that meet all the
    /// criteria. Each criterion has its range, of which only the top left cell
    /// counts here. A cell of a range is only evaluated if the ranges before it
    /// meet their criteria.
    fn walk_ifs<F>(
        &mut self,
        ranges: &[Range],
        criteria: &[Criterion<'_>],
        size: (i32, i32),
        mut on_match: F,
    ) -> Result<(), CalcResult>
    where
        F: FnMut(&mut Self, usize) -> Result<(), CalcResult>,
    {
        let (rows, columns) = size;
        if rows < 1 || columns < 1 {
            return Ok(());
        }
        let areas: Vec<Option<Arc<ReadArea>>> = ranges
            .iter()
            .enumerate()
            .map(|(index, range)| {
                let last = CellReferenceIndex {
                    sheet: range.left.sheet,
                    row: range.left.row + rows - 1,
                    column: range.left.column + columns - 1,
                };
                self.read_again(range.left, last, index == 0)
            })
            .collect();
        // Where to look: the fewest cells that an index gives. The one of the first
        // range can always be used, because its cells are all read. Another one
        // leaves cells of the first ranges without being looked at, which makes no
        // difference if they are settled and nobody has to know what was empty.
        let is_free = !self.evaluation.record_reads && areas.iter().all(Option::is_some);
        let candidates = areas
            .iter()
            .zip(criteria)
            .take(if is_free { areas.len() } else { 1 })
            .filter_map(|(area, c)| {
                criteria_candidates(c.value, area.as_deref()?, c.locale, c.date_system)
            })
            .min_by_key(Vec::len);
        let count = rows as usize * columns as usize;
        let mut check = |model: &mut Self, at: usize| -> Result<(), CalcResult> {
            for (index, (range, criterion)) in ranges.iter().zip(criteria).enumerate() {
                let is_met = match &areas[index] {
                    Some(area) => {
                        let value = &area[at];
                        if index > 0 && matches!(value, CalcResult::EmptyCell) {
                            model.record_seen(cell_at(range.left, columns, at), Seen::Empty);
                        }
                        (criterion.is_met)(value)
                    }
                    None => {
                        let value = model.evaluate_cell(cell_at(range.left, columns, at));
                        (criterion.is_met)(&value)
                    }
                };
                if !is_met {
                    return Ok(());
                }
            }
            on_match(model, at)
        };
        match candidates {
            Some(candidates) => candidates.into_iter().try_for_each(|at| check(self, at)),
            None => (0..count).try_for_each(|at| check(self, at)),
        }
    }

    /// The value in a position of an area that starts in `left`, from what was
    /// read of it or evaluating the cell.
    fn value_at(
        &mut self,
        area: &Option<Arc<ReadArea>>,
        left: CellReferenceIndex,
        columns: i32,
        at: usize,
    ) -> CalcResult {
        let Some(area) = area else {
            return self.evaluate_cell(cell_at(left, columns, at));
        };
        if matches!(area[at], CalcResult::EmptyCell) {
            self.record_seen(cell_at(left, columns, at), Seen::Empty);
        }
        area[at].clone()
    }

    /// The range that is tested and the range of the values of SUMIF and
    /// AVERAGEIF.
    ///
    /// Only the top left cell of the range of values counts: the values are the
    /// cells in the positions of the range that is tested, so
    /// `SUMIF(A1:A9,"x",B1)` adds over B1:B9 and `SUMIF(A1:A3,"x",B1:B9)` over
    /// B1:B3.
    fn if_ranges(
        &mut self,
        criteria_range: &Node,
        value_range: &Node,
        cell: CellReferenceIndex,
    ) -> Result<(Range, Range), CalcResult> {
        let mut value_range = self.node_to_range(value_range, cell)?;
        let criteria_range = self.node_to_range(criteria_range, cell)?;
        value_range.right.row = (value_range.left.row + criteria_range.right.row
            - criteria_range.left.row)
            .min(LAST_ROW);
        value_range.right.column = (value_range.left.column + criteria_range.right.column
            - criteria_range.left.column)
            .min(LAST_COLUMN);
        Ok((criteria_range, value_range))
    }

    /// Evaluates `node` and requires it to be a single-sheet range.
    ///
    /// The node is evaluated in reference context, so a reference stays a range
    /// even when it points at a single cell: `COUNTIF(A1,"x")` counts over the
    /// 1x1 range A1, as in Excel.
    fn node_to_range(
        &mut self,
        node: &Node,
        cell: CellReferenceIndex,
    ) -> Result<Range, CalcResult> {
        let value = self.evaluate_node_with_reference(node, cell);
        if value.is_error() {
            return Err(value);
        }
        if let CalcResult::Range { left, right } = value {
            if left.sheet != right.sheet {
                return Err(CalcResult::new_error(
                    Error::VALUE,
                    cell,
                    "Ranges are in different sheets".to_string(),
                ));
            }
            Ok(Range { left, right })
        } else {
            Err(CalcResult::new_error(
                Error::VALUE,
                cell,
                "Expected a range".to_string(),
            ))
        }
    }

    pub(crate) fn sumif(
        &mut self,
        criteria_range: &Node,
        criteria: &Node,
        sum_range: &Node,
        cell: CellReferenceIndex,
    ) -> CalcResult {
        let (criteria_range, sum_range) = match self.if_ranges(criteria_range, sum_range, cell) {
            Ok(ranges) => ranges,
            Err(e) => return e,
        };
        let criterion = self.evaluate_node_in_context(criteria, cell);
        let fn_criteria = [Criterion::new(&criterion, self.locale, self.date_system())];
        let mut total = 0.0;
        match self.run_ifs(
            &sum_range,
            std::slice::from_ref(&criteria_range),
            &fn_criteria,
            cell,
            |v| total += v,
        ) {
            Ok(()) => CalcResult::Number(total),
            Err(e) => e,
        }
    }

    pub(crate) fn fn_averageifs(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        let mut total = 0.0;
        let mut count = 0.0;

        let average = |value: f64| {
            total += value;
            count += 1.0;
        };
        if let Err(e) = self.apply_ifs(args, cell, average) {
            return e;
        }

        if count == 0.0 {
            return CalcResult::Error {
                error: Error::DIV,
                origin: cell,
                message: "division by 0".to_string(),
            };
        }
        CalcResult::Number(total / count)
    }

    pub(crate) fn fn_minifs(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        let mut min = f64::INFINITY;
        let apply_min = |value: f64| min = value.min(min);
        if let Err(e) = self.apply_ifs(args, cell, apply_min) {
            return e;
        }

        if min.is_infinite() {
            min = 0.0;
        }
        CalcResult::Number(min)
    }

    pub(crate) fn fn_maxifs(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        let mut max = -f64::INFINITY;
        let apply_max = |value: f64| max = value.max(max);
        if let Err(e) = self.apply_ifs(args, cell, apply_max) {
            return e;
        }
        if max.is_infinite() {
            max = 0.0;
        }
        CalcResult::Number(max)
    }
}
