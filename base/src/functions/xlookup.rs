use std::sync::Arc;

use crate::{
    calc_result::CalcResult,
    cast::calc_result_to_array_node,
    expressions::{
        parser::{ArrayNode, Node},
        token::Error,
        types::CellReferenceIndex,
    },
    model::Model,
};

use super::{
    binary_search::{
        binary_search_descending_or_greater, binary_search_descending_or_smaller,
        binary_search_or_greater, binary_search_or_smaller,
    },
    lookup_and_reference::array_node_to_calc_result,
    read_area::ReadArea,
    util::{compare_values_blanks_last, from_wildcard_to_regex, result_matches_regex},
};

#[derive(PartialEq)]
enum SearchMode {
    StartAtFirstItem = 1,
    StartAtLastItem = -1,
    BinarySearchDescending = -2,
    BinarySearchAscending = 2,
}

#[derive(PartialEq)]
enum MatchMode {
    ExactMatchSmaller = -1,
    ExactMatch = 0,
    ExactMatchLarger = 1,
    WildcardMatch = 2,
}

// lookup_value in array, match_mode search_mode
fn linear_search(
    lookup_value: &CalcResult,
    array: &ReadArea,
    search_mode: SearchMode,
    match_mode: MatchMode,
) -> Option<usize> {
    let length = array.len();

    match match_mode {
        MatchMode::ExactMatch => {
            // exact match
            if let Some(ends) = array.ends_of_equals(lookup_value) {
                let from_start = search_mode == SearchMode::StartAtFirstItem;
                return ends.map(|(first, last)| if from_start { first } else { last });
            }
            for l in 0..length {
                let index = if search_mode == SearchMode::StartAtFirstItem {
                    l
                } else {
                    length - l - 1
                };

                let value = &array[index];
                if compare_values_blanks_last(value, lookup_value) == 0 {
                    return Some(index);
                }
            }
            return None;
        }
        MatchMode::ExactMatchSmaller | MatchMode::ExactMatchLarger => {
            // exact match, if none found return the next smaller/larger item
            let mut found_index = 0;
            let mut approx = None;
            let m_mode = match_mode as i32;
            for l in 0..length {
                let index = if search_mode == SearchMode::StartAtFirstItem {
                    l
                } else {
                    length - l - 1
                };

                let value = &array[index];
                let c = compare_values_blanks_last(value, lookup_value);
                if c == 0 {
                    return Some(index);
                } else if c == m_mode {
                    match approx {
                        None => {
                            approx = Some(value.clone());
                            found_index = index;
                        }
                        Some(ref p) => {
                            if compare_values_blanks_last(p, value) == m_mode {
                                approx = Some(value.clone());
                                found_index = index;
                            }
                        }
                    }
                }
            }
            if approx.is_none() {
                return None;
            } else {
                return Some(found_index);
            }
        }
        MatchMode::WildcardMatch => {
            let result_matches: Box<dyn Fn(&CalcResult) -> bool> =
                if let CalcResult::String(s) = &lookup_value {
                    if let Ok(reg) = from_wildcard_to_regex(&s.to_lowercase(), true) {
                        Box::new(move |x| result_matches_regex(x, &reg))
                    } else {
                        Box::new(move |_| false)
                    }
                } else {
                    Box::new(move |x| compare_values_blanks_last(x, lookup_value) == 0)
                };
            for l in 0..length {
                let index = if search_mode == SearchMode::StartAtFirstItem {
                    l
                } else {
                    length - l - 1
                };
                let value = &array[index];
                if result_matches(value) {
                    return Some(index);
                }
            }
        }
    }
    None
}

/// The array that XLOOKUP searches or the one that it gives values of
enum LookupArgument {
    Range {
        left: CellReferenceIndex,
        right: CellReferenceIndex,
    },
    Array(Vec<Vec<ArrayNode>>),
}

impl LookupArgument {
    fn dimensions(&self) -> (usize, usize) {
        match self {
            LookupArgument::Range { left, right } => (
                (right.row - left.row + 1) as usize,
                (right.column - left.column + 1) as usize,
            ),
            LookupArgument::Array(array) => (array.len(), array.first().map_or(0, Vec::len)),
        }
    }

    /// A row of it. It is a reference if it comes from a range.
    fn row(self, index: usize, cell: CellReferenceIndex) -> CalcResult {
        match self {
            LookupArgument::Range { left, right } => {
                let row = left.row + index as i32;
                CalcResult::Range {
                    left: CellReferenceIndex { row, ..left },
                    right: CellReferenceIndex { row, ..right },
                }
            }
            LookupArgument::Array(array) => {
                array_or_value(array.into_iter().skip(index).take(1).collect(), cell)
            }
        }
    }

    /// A column of it. It is a reference if it comes from a range.
    fn column(self, index: usize, cell: CellReferenceIndex) -> CalcResult {
        match self {
            LookupArgument::Range { left, right } => {
                let column = left.column + index as i32;
                CalcResult::Range {
                    left: CellReferenceIndex { column, ..left },
                    right: CellReferenceIndex { column, ..right },
                }
            }
            LookupArgument::Array(array) => array_or_value(
                array
                    .into_iter()
                    .map(|row| row.into_iter().skip(index).take(1).collect())
                    .collect(),
                cell,
            ),
        }
    }
}

fn array_or_value(array: Vec<Vec<ArrayNode>>, cell: CellReferenceIndex) -> CalcResult {
    match array.as_slice() {
        [row] => match row.as_slice() {
            [value] => array_node_to_calc_result(value, cell),
            _ => CalcResult::Array(array),
        },
        _ => CalcResult::Array(array),
    }
}

impl<'a> Model<'a> {
    /// The XLOOKUP function searches a range or an array, and then returns the item corresponding
    /// to the first match it finds. If no match exists, then XLOOKUP can return the closest (approximate) match.
    /// =XLOOKUP(lookup_value, lookup_array, return_array, [if_not_found], [match_mode], [search_mode])
    ///
    /// lookup_array must be a column or a row. return_array must have as many rows, or as many
    /// columns. If it has more than one column, or row, XLOOKUP gives all the row, or the column.
    /// Otherwise #VALUE! is returned
    ///
    /// [if_not_found]
    /// Where a valid match is not found, return the [if_not_found] text you supply.
    /// If a valid match is not found, and [if_not_found] is missing, #N/A is returned.
    ///
    /// [match_mode]
    /// Specify the match type:
    ///   *  0 - Exact match. If none found, return #N/A. This is the default.
    ///   * -1 - Exact match. If none found, return the next smaller item.
    ///   *  1 - Exact match. If none found, return the next larger item.
    ///   *  2 - A wildcard match where *, ?, and ~ have special meaning.
    ///
    /// [search_mode]
    /// Specify the search mode to use:
    ///   *  1 - Perform a search starting at the first item. This is the default.
    ///   * -1 - Perform a reverse search starting at the last item.
    ///   *  2 - Perform a binary search that relies on lookup_array being sorted
    ///      in ascending order. If not sorted, invalid results will be returned.
    ///   * -2 - Perform a binary search that relies on lookup_array being sorted
    ///     in descending order. If not sorted, invalid results will be returned.
    pub(crate) fn fn_xlookup(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        match self.xlookup_reference(args, cell) {
            CalcResult::Range { left, right } if left == right => self.evaluate_cell(left),
            result => result,
        }
    }

    /// XLOOKUP where a reference is expected. If it gives values of a range the
    /// result is a reference, also to a single cell, that is not evaluated.
    pub(crate) fn xlookup_reference(
        &mut self,
        args: &[Node],
        cell: CellReferenceIndex,
    ) -> CalcResult {
        if args.len() < 3 || args.len() > 6 {
            return CalcResult::new_args_number_error(cell);
        }
        let lookup_value = self.evaluate_node_in_context(&args[0], cell);
        if lookup_value.is_error() {
            return lookup_value;
        }
        // Get optional arguments
        let if_not_found = if args.len() >= 4 {
            let v = self.evaluate_node_with_reference(&args[3], cell);
            match v {
                CalcResult::EmptyArg => CalcResult::Error {
                    error: Error::NA,
                    origin: cell,
                    message: "Not found".to_string(),
                },
                _ => v,
            }
        } else {
            // default
            CalcResult::Error {
                error: Error::NA,
                origin: cell,
                message: "Not found".to_string(),
            }
        };
        let match_mode = if args.len() >= 5 {
            match self.get_number(&args[4], cell) {
                Ok(c) => match c.floor() as i32 {
                    -1 => MatchMode::ExactMatchSmaller,
                    1 => MatchMode::ExactMatchLarger,
                    0 => MatchMode::ExactMatch,
                    2 => MatchMode::WildcardMatch,
                    _ => {
                        return CalcResult::Error {
                            error: Error::VALUE,
                            origin: cell,
                            message: "Unexpected number".to_string(),
                        };
                    }
                },
                Err(s) => return s,
            }
        } else {
            // default
            MatchMode::ExactMatch
        };
        let search_mode = if args.len() == 6 {
            match self.get_number(&args[5], cell) {
                Ok(c) => match c.floor() as i32 {
                    1 => SearchMode::StartAtFirstItem,
                    -1 => SearchMode::StartAtLastItem,
                    -2 => SearchMode::BinarySearchDescending,
                    2 => SearchMode::BinarySearchAscending,
                    _ => {
                        return CalcResult::Error {
                            error: Error::VALUE,
                            origin: cell,
                            message: "Unexpected number".to_string(),
                        };
                    }
                },
                Err(s) => return s,
            }
        } else {
            // default
            SearchMode::StartAtFirstItem
        };
        let is_binary = matches!(
            search_mode,
            SearchMode::BinarySearchAscending | SearchMode::BinarySearchDescending
        );
        if is_binary && match_mode == MatchMode::WildcardMatch {
            return CalcResult::new_error(
                Error::VALUE,
                cell,
                "Cannot use wildcard in binary search".to_string(),
            );
        }

        let lookup = match self.lookup_argument(&args[1], cell) {
            Ok(lookup) => lookup,
            Err(error) => return error,
        };
        let (rows, columns) = lookup.dimensions();
        if rows != 1 && columns != 1 {
            return CalcResult::new_error(
                Error::VALUE,
                cell,
                "Second argument must be a vector".to_string(),
            );
        }
        let result = match self.lookup_argument(&args[2], cell) {
            Ok(result) => result,
            Err(error) => return error,
        };
        // The vector is looked up in the rows of the result if it is a column
        // and in its columns if it is a row. The other dimension of the result
        // is free: XLOOKUP gives all the row or all the column. A single value
        // can be looked up in both.
        let (result_rows, result_columns) = result.dimensions();
        let in_rows = columns == 1 && result_rows == rows;
        let in_columns = rows == 1 && result_columns == columns;
        if !in_rows && !in_columns {
            return CalcResult::new_error(
                Error::VALUE,
                cell,
                "Arrays must be of the same size".to_string(),
            );
        }

        let values = match self.lookup_values(lookup, cell) {
            Ok(values) => values,
            Err(error) => return error,
        };
        let index = if is_binary {
            let index = match (&match_mode, &search_mode) {
                (MatchMode::ExactMatchLarger, SearchMode::BinarySearchAscending) => {
                    binary_search_or_greater(&lookup_value, &values)
                }
                (MatchMode::ExactMatchLarger, _) => {
                    binary_search_descending_or_greater(&lookup_value, &values)
                }
                (_, SearchMode::BinarySearchAscending) => {
                    binary_search_or_smaller(&lookup_value, &values)
                }
                _ => binary_search_descending_or_smaller(&lookup_value, &values),
            };
            index.map(|index| index as usize).filter(|index| {
                match_mode != MatchMode::ExactMatch
                    || values
                        .get(*index)
                        .is_some_and(|value| compare_values_blanks_last(value, &lookup_value) == 0)
            })
        } else {
            linear_search(&lookup_value, &values, search_mode, match_mode)
        };
        match index {
            Some(index) if in_rows => result.row(index, cell),
            Some(index) => result.column(index, cell),
            None => if_not_found,
        }
    }

    fn lookup_argument(
        &mut self,
        node: &Node,
        cell: CellReferenceIndex,
    ) -> Result<LookupArgument, CalcResult> {
        match self.evaluate_node_with_reference(node, cell) {
            CalcResult::Range { left, right } if left.sheet == right.sheet => {
                Ok(LookupArgument::Range { left, right })
            }
            CalcResult::Array(array) if !array.is_empty() => Ok(LookupArgument::Array(array)),
            error @ CalcResult::Error { .. } => Err(error),
            CalcResult::Array(_)
            | CalcResult::Range { .. }
            | CalcResult::Union(_)
            | CalcResult::Lambda(_) => Err(CalcResult::new_error(
                Error::VALUE,
                cell,
                "Range or array expected".to_string(),
            )),
            value => Ok(LookupArgument::Array(vec![vec![
                calc_result_to_array_node(value),
            ]])),
        }
    }

    /// The values of a vector. A whole column or row is read only as far as the
    /// used area of the sheet.
    fn lookup_values(
        &mut self,
        vector: LookupArgument,
        cell: CellReferenceIndex,
    ) -> Result<Arc<ReadArea>, CalcResult> {
        match vector {
            LookupArgument::Range { left, right } => {
                let (row, column) = self
                    .clip_to_used_area(left.sheet, left.row, left.column, right.row, right.column)
                    .map_err(|message| CalcResult::new_error(Error::ERROR, cell, message))?;
                let is_column = left.column == right.column;
                let right = CellReferenceIndex {
                    sheet: left.sheet,
                    row,
                    column,
                };
                Ok(self.prepare_array(&left, &right, is_column))
            }
            LookupArgument::Array(array) => {
                let values: Vec<CalcResult> = array
                    .iter()
                    .flatten()
                    .map(|value| array_node_to_calc_result(value, cell))
                    .collect();
                Ok(Arc::new(values.into()))
            }
        }
    }
}
