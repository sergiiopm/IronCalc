use crate::expressions::types::CellReferenceIndex;
use crate::functions::statistical::running_stats::RunningStats;
use crate::{
    calc_result::CalcResult, expressions::parser::Node, expressions::token::Error, model::Model,
};

impl<'a> Model<'a> {
    // DEVSQ(number1, [number2], ...)
    pub(crate) fn fn_devsq(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        if args.is_empty() {
            return CalcResult::new_args_number_error(cell);
        }

        let mut stats = RunningStats::default();

        if let Err(e) = self.for_each_value(args, cell, |f| stats.add(f)) {
            return e;
        }

        if stats.count() == 0 {
            // No numeric data at all
            return CalcResult::new_error(
                Error::NUM,
                cell,
                "DEVSQ with no numeric data".to_string(),
            );
        }

        CalcResult::Number(stats.sum_sq_dev())
    }
}
