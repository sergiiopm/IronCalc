//! What the functions that search a range read of it, kept for the next one.
//!
//! A sheet with a table usually has thousands of formulas that search it, all of
//! them in the same range: `=VLOOKUP(A2,Data!$A$2:$C$20001,3,FALSE)` copied down.
//! Each one read the whole column. Now the second formula that reads a range keeps
//! what it holds, with an index of its numbers and texts, and the following ones
//! only look there.
//!
//! Nothing here changes a result, nor which cells are evaluated. An area is only
//! kept if every cell of it is settled: a constant, nothing, or a formula already
//! evaluated in this pass, that will not change until the pass ends. Reading it is
//! then the same as evaluating its cells. If a cell is not settled the caller goes
//! on cell by cell, as if the area did not exist. A position without a value is
//! put on record as usual (`Model::record_seen`), so that an array that spills
//! into it restarts the pass.
//!
//! The areas are thrown away when the evaluation ends.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use crate::calc_result::CalcResult;
use crate::evaluation::{CellState, KeyBuild, Seen};
use crate::expressions::types::CellReferenceIndex;
use crate::functions::collation::text_key;
use crate::model::Model;
use crate::types::{ArrayKind, Cell};

/// Smaller areas are read as fast as they are found.
const MIN_CELLS: usize = 16;

/// The most cells that all the areas kept can have together. The ranges that do
/// not fit are read cell by cell.
const MAX_CELLS: usize = 4_000_000;

/// Positions sorted by what they hold and, if it is the same, by position.
type Sorted<K> = Vec<(K, u32)>;

/// The values of a range, row by row.
pub(crate) struct ReadArea {
    values: Vec<CalcResult>,
    /// Whether other formulas will read it, so that an index is worth making.
    is_kept: bool,
    numbers: OnceLock<Sorted<f64>>,
    /// The texts in lower case
    texts: OnceLock<Sorted<String>>,
    /// The texts as `compare_texts` compares them
    ordered_texts: OnceLock<Sorted<Vec<u32>>>,
    /// The texts that are read as a number
    text_numbers: OnceLock<Sorted<f64>>,
}

/// The positions of `sorted` that hold something from `first` to `last`.
fn between<'s, K: PartialOrd>(sorted: &'s [(K, u32)], first: &K, last: &K) -> &'s [(K, u32)] {
    let start = sorted.partition_point(|(key, _)| key < first);
    let end = sorted.partition_point(|(key, _)| key <= last);
    &sorted[start..end.max(start)]
}

fn sort_numbers(mut numbers: Sorted<f64>) -> Sorted<f64> {
    numbers.retain(|(number, _)| !number.is_nan());
    numbers.sort_unstable_by(|a, b| {
        a.0.partial_cmp(&b.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.1.cmp(&b.1))
    });
    numbers
}

impl From<Vec<CalcResult>> for ReadArea {
    fn from(values: Vec<CalcResult>) -> Self {
        ReadArea {
            values,
            is_kept: false,
            numbers: OnceLock::new(),
            texts: OnceLock::new(),
            ordered_texts: OnceLock::new(),
            text_numbers: OnceLock::new(),
        }
    }
}

impl std::ops::Deref for ReadArea {
    type Target = [CalcResult];
    fn deref(&self) -> &[CalcResult] {
        &self.values
    }
}

impl ReadArea {
    /// Whether an index of it is worth making.
    pub(crate) fn is_kept(&self) -> bool {
        self.is_kept
    }

    fn collect<K>(&self, key: impl Fn(&CalcResult) -> Option<K>) -> Sorted<K> {
        self.values
            .iter()
            .enumerate()
            .filter_map(|(position, value)| key(value).map(|key| (key, position as u32)))
            .collect()
    }

    /// The positions of the numbers from `first` to `last`.
    pub(crate) fn numbers_between(&self, first: f64, last: f64) -> &[(f64, u32)] {
        let numbers = self.numbers.get_or_init(|| {
            sort_numbers(self.collect(|value| match value {
                CalcResult::Number(number) => Some(*number),
                _ => None,
            }))
        });
        between(numbers, &first, &last)
    }

    /// The positions of the texts that `read` takes for a number from `first` to
    /// `last`. `read` has to be the same during an evaluation.
    pub(crate) fn text_numbers_between(
        &self,
        first: f64,
        last: f64,
        read: impl Fn(&str) -> Option<f64>,
    ) -> &[(f64, u32)] {
        let numbers = self.text_numbers.get_or_init(|| {
            sort_numbers(self.collect(|value| match value {
                CalcResult::String(text) => read(text),
                _ => None,
            }))
        });
        between(numbers, &first, &last)
    }

    /// The positions of a text, in order. `text` has to be in lower case.
    pub(crate) fn texts(&self, text: &String) -> &[(String, u32)] {
        let texts = self.texts.get_or_init(|| {
            let mut texts = self.collect(|value| match value {
                CalcResult::String(text) => Some(text.to_lowercase()),
                _ => None,
            });
            texts.sort_unstable();
            texts
        });
        between(texts, text, text)
    }

    /// The first and the last position of the values that are equal to `target`
    /// for `compare_values_blanks_last`, if the index can tell.
    #[allow(clippy::type_complexity)]
    pub(crate) fn ends_of_equals(&self, target: &CalcResult) -> Option<Option<(usize, usize)>> {
        fn ends<K>(found: &[(K, u32)]) -> Option<(usize, usize)> {
            Some((found.first()?.1 as usize, found.last()?.1 as usize))
        }
        if !self.is_kept {
            return None;
        }
        match target {
            CalcResult::Number(number) => Some(ends(self.numbers_between(*number, *number))),
            CalcResult::String(text) => {
                let texts = self.ordered_texts.get_or_init(|| {
                    let mut texts = self.collect(|value| match value {
                        CalcResult::String(text) => Some(text_key(text)),
                        _ => None,
                    });
                    texts.sort_unstable();
                    texts
                });
                let key = text_key(text);
                Some(ends(between(texts, &key, &key)))
            }
            _ => None,
        }
    }
}

/// `(sheet, first row, first column, last row, last column)`
type AreaKey = (u32, i32, i32, i32, i32);

enum KnownArea {
    /// Read by one formula. Many ranges are read only once, as the ones of a
    /// running total, so nothing is kept of them.
    ReadOnce,
    Kept {
        area: Arc<ReadArea>,
        /// Whether the positions without a value are on record
        is_recorded: bool,
    },
}

/// The areas read in the evaluation that is running.
#[derive(Default)]
pub(crate) struct ReadAreas {
    is_on: bool,
    known: HashMap<AreaKey, KnownArea, KeyBuild>,
    /// The cells of all the areas kept
    cells: usize,
}

impl ReadAreas {
    /// Whether an evaluation is running.
    pub(crate) fn is_on(&self) -> bool {
        self.is_on
    }

    /// Forgets everything, and keeps areas from now on if `is_on`.
    pub(crate) fn restart(&mut self, is_on: bool) {
        *self = ReadAreas {
            is_on,
            ..Default::default()
        };
    }

    /// Forgets the areas with a cell of a rectangle, because an array is going to
    /// write there. If a formula depends on one of those cells being empty the
    /// pass starts again, but an area may have more cells than what was looked at.
    pub(crate) fn forget(&mut self, (sheet, row1, column1, row2, column2): AreaKey) {
        self.known.retain(|key, _| {
            key.0 != sheet || key.1 > row2 || key.3 < row1 || key.2 > column2 || key.4 < column1
        });
    }
}

impl<'a> Model<'a> {
    /// The values of a range, if another formula has read it before and all its
    /// cells are settled. `None` says nothing about the range: the caller reads it
    /// cell by cell.
    ///
    /// `is_whole` tells that the formula depends on every cell. If it is false the
    /// caller puts on record the empty cells that it looks at.
    pub(crate) fn read_again(
        &mut self,
        left: CellReferenceIndex,
        right: CellReferenceIndex,
        is_whole: bool,
    ) -> Option<Arc<ReadArea>> {
        let evaluation = &mut self.evaluation;
        if !evaluation.read_areas.is_on || evaluation.restart.is_some() || evaluation.unwinding {
            return None;
        }
        let width = (right.column - left.column + 1).max(0) as usize;
        let height = (right.row - left.row + 1).max(0) as usize;
        let cells = width * height;
        if cells < MIN_CELLS {
            return None;
        }
        let key = (left.sheet, left.row, left.column, right.row, right.column);
        let areas = &mut evaluation.read_areas;
        let (area, was_recorded) = match areas.known.get(&key) {
            None => {
                areas.known.insert(key, KnownArea::ReadOnce);
                return None;
            }
            Some(KnownArea::Kept { area, is_recorded }) => (Arc::clone(area), *is_recorded),
            Some(KnownArea::ReadOnce) => {
                if areas.cells + cells > MAX_CELLS {
                    return None;
                }
                let area = Arc::new(ReadArea {
                    is_kept: true,
                    ..ReadArea::from(self.settled_values(left, right)?)
                });
                self.evaluation.read_areas.cells += cells;
                (area, false)
            }
        };
        let is_recorded = was_recorded || is_whole;
        if is_recorded && !was_recorded && self.evaluation.record_reads {
            for (position, value) in area.iter().enumerate() {
                if matches!(value, CalcResult::EmptyCell) {
                    let empty = CellReferenceIndex {
                        sheet: left.sheet,
                        row: left.row + (position / width) as i32,
                        column: left.column + (position % width) as i32,
                    };
                    self.record_seen(empty, Seen::Empty);
                }
            }
        }
        let known = KnownArea::Kept {
            area: Arc::clone(&area),
            is_recorded,
        };
        self.evaluation.read_areas.known.insert(key, known);
        Some(area)
    }

    /// What `evaluate_cell` would give for each cell of a range, if it would not
    /// evaluate any formula nor find one that is running.
    fn settled_values(
        &self,
        left: CellReferenceIndex,
        right: CellReferenceIndex,
    ) -> Option<Vec<CalcResult>> {
        let sheet = left.sheet;
        let sheet_data = &self.workbook.worksheets.get(sheet as usize)?.sheet_data;
        let width = (right.column - left.column + 1) as usize;
        let mut values = Vec::with_capacity(width * (right.row - left.row + 1) as usize);
        let is_evaluated = |row: i32, column: i32| {
            let state = self.evaluation.cells.get(&(sheet, row, column));
            state == Some(&CellState::Evaluated)
        };
        for row in left.row..=right.row {
            let end = values.len() + width;
            for (column, cell) in sheet_data.cells_in_row_between(row, left.column, right.column) {
                let is_settled = match &*cell {
                    Cell::CellFormula { .. } | Cell::ArrayFormula { .. } => {
                        is_evaluated(row, column)
                    }
                    Cell::SpillCell { a, .. } => {
                        let anchor = CellReferenceIndex {
                            sheet,
                            row: a.0,
                            column: a.1,
                        };
                        match self.fetch_cell(anchor).as_deref() {
                            Some(Cell::ArrayFormula {
                                kind: ArrayKind::Cse | ArrayKind::Dynamic,
                                ..
                            }) => is_evaluated(a.0, a.1),
                            // Its array is gone: it counts as empty
                            _ => continue,
                        }
                    }
                    _ => true,
                };
                if !is_settled {
                    return None;
                }
                let position = end - width + (column - left.column) as usize;
                values.resize(position, CalcResult::EmptyCell);
                values.push(self.get_cell_value(&cell, CellReferenceIndex { sheet, row, column }));
            }
            values.resize(end, CalcResult::EmptyCell);
        }
        Some(values)
    }
}
