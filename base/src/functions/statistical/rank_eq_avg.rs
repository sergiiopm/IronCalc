use crate::expressions::types::CellReferenceIndex;
use crate::{
    calc_result::CalcResult, expressions::parser::Node, expressions::token::Error, model::Model,
};

/// How many values go before a number, and how many are the same
struct Position {
    better: usize,
    equal: usize,
}

impl<'a> Model<'a> {
    /// The numbers of the second argument of RANK.*
    fn collect_rank_values(
        &mut self,
        arg: &Node,
        cell: CellReferenceIndex,
    ) -> Result<Vec<f64>, CalcResult> {
        let values = match self.evaluate_reference_or_union(arg, cell) {
            CalcResult::Array(array) => self.values_from_array(array).map_err(|e| {
                CalcResult::new_error(
                    Error::VALUE,
                    cell,
                    format!("Unsupported array argument: {e}"),
                )
            })?,
            CalcResult::Range { left, right } => self.values_from_used_range(left, right, cell)?,
            CalcResult::Union(areas) => {
                let mut values = Vec::new();
                for area in areas {
                    values.extend(self.values_from_used_range(area.left, area.right, cell)?);
                }
                values
            }
            error @ CalcResult::Error { .. } => return Err(error),
            other => vec![Some(self.cast_to_number(other, cell)?)],
        };
        Ok(values
            .into_iter()
            .flatten()
            .filter(|v| !v.is_nan())
            .collect())
    }

    fn rank_position(
        &mut self,
        args: &[Node],
        cell: CellReferenceIndex,
    ) -> Result<Position, CalcResult> {
        if !(2..=3).contains(&args.len()) {
            return Err(CalcResult::new_args_number_error(cell));
        }
        let number = self.get_number_no_bools(&args[0], cell)?;
        let values = self.collect_rank_values(&args[1], cell)?;
        let is_ascending = match args.get(2) {
            Some(order) => self.get_number(order, cell)? != 0.0,
            None => false,
        };
        let better = values
            .iter()
            .filter(|v| {
                if is_ascending {
                    **v < number
                } else {
                    **v > number
                }
            })
            .count();
        let equal = values.iter().filter(|v| **v == number).count();
        if equal == 0 {
            return Err(CalcResult::new_error(
                Error::NA,
                cell,
                "Number not found in reference".to_string(),
            ));
        }
        Ok(Position { better, equal })
    }

    // RANK.EQ(number, ref, [order])
    pub(crate) fn fn_rank_eq(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        match self.rank_position(args, cell) {
            Ok(position) => CalcResult::Number(position.better as f64 + 1.0),
            Err(e) => e,
        }
    }

    // RANK.AVG(number, ref, [order])
    pub(crate) fn fn_rank_avg(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        match self.rank_position(args, cell) {
            // The equal values are in the positions (better + 1) ..= (better +
            // equal): the average of them
            Ok(Position { better, equal }) => {
                CalcResult::Number(better as f64 + (equal as f64 + 1.0) / 2.0)
            }
            Err(e) => e,
        }
    }
}
