use crate::expressions::types::CellReferenceIndex;
use crate::functions::statistical::running_stats::RunningStats;
use crate::{
    calc_result::CalcResult, expressions::parser::Node, expressions::token::Error, model::Model,
};

impl<'a> Model<'a> {
    pub(crate) fn fn_var_p(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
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
                "VAR.P with no numeric data".to_string(),
            );
        }

        CalcResult::Number(stats.var_p())
    }

    pub(crate) fn fn_var_s(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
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
                "VAR.S requires at least two numeric values".to_string(),
            );
        }

        CalcResult::Number(stats.var_s())
    }

    pub(crate) fn fn_vara(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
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
                "VARA requires at least two numeric values".to_string(),
            );
        }

        CalcResult::Number(stats.var_s())
    }

    pub(crate) fn fn_varpa(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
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
                "VARPA with no numeric data".to_string(),
            );
        }

        CalcResult::Number(stats.var_p())
    }
}
