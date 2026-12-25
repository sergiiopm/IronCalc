use crate::expressions::types::CellReferenceIndex;
use crate::functions::statistical::running_stats::RunningStats;
use crate::{
    calc_result::CalcResult, expressions::parser::Node, expressions::token::Error, model::Model,
};

impl<'a> Model<'a> {
    pub(crate) fn fn_stdev_p(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        if args.is_empty() {
            return CalcResult::new_args_number_error(cell);
        }

        let mut stats = RunningStats::default();

        if let Err(e) = self.for_each_value(args, cell, |f| stats.add(f)) {
            return e;
        }

        if stats.count() == 0 {
            return CalcResult::new_error(
                Error::DIV,
                cell,
                "STDEV.P with no numeric data".to_string(),
            );
        }

        CalcResult::Number(stats.var_p().sqrt())
    }

    pub(crate) fn fn_stdev_s(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        if args.is_empty() {
            return CalcResult::new_args_number_error(cell);
        }

        let mut stats = RunningStats::default();

        if let Err(e) = self.for_each_value(args, cell, |f| stats.add(f)) {
            return e;
        }

        if stats.count() <= 1 {
            return CalcResult::new_error(
                Error::DIV,
                cell,
                "STDEV.S requires at least two numeric values".to_string(),
            );
        }

        CalcResult::Number(stats.var_s().sqrt())
    }

    pub(crate) fn fn_stdeva(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        if args.is_empty() {
            return CalcResult::new_args_number_error(cell);
        }

        let mut stats = RunningStats::default();

        if let Err(e) = self.for_each_value_a(args, cell, |f| stats.add(f)) {
            return e;
        }

        if stats.count() <= 1 {
            return CalcResult::new_error(
                Error::DIV,
                cell,
                "STDEVA requires at least two numeric values".to_string(),
            );
        }

        CalcResult::Number(stats.var_s().sqrt())
    }

    pub(crate) fn fn_stdevpa(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        if args.is_empty() {
            return CalcResult::new_args_number_error(cell);
        }

        let mut stats = RunningStats::default();

        if let Err(e) = self.for_each_value_a(args, cell, |f| stats.add(f)) {
            return e;
        }

        if stats.count() == 0 {
            return CalcResult::new_error(
                Error::DIV,
                cell,
                "STDEVPA with no numeric data".to_string(),
            );
        }

        CalcResult::Number(stats.var_p().sqrt())
    }
}
