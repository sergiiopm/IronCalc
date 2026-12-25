use std::cmp::Ordering;

use crate::expressions::parser::ArrayNode;
use crate::expressions::types::CellReferenceIndex;
use crate::number_format::ExcelSum;
use crate::{
    calc_result::CalcResult, expressions::parser::Node, expressions::token::Error, model::Model,
};

/// The values that count in the references and arrays given to a function that
/// takes any number of arguments.
#[derive(Clone, Copy, PartialEq)]
enum ValuesThatCount {
    /// Only numbers: AVERAGE, STDEV.S
    Numbers,
    /// In references booleans, and texts as 0. In arrays only numbers: STDEVA
    AllInReferences,
    /// The same, but texts are also 0 in arrays: AVERAGEA
    AllInReferencesAndTexts,
}

impl<'a> Model<'a> {
    /// Calls `f` with each number in the arguments of a function like AVERAGE,
    /// STDEV.S or MEDIAN:
    ///
    /// * In references, also to a single cell, and in arrays only the numbers
    ///   count. Booleans and texts are ignored.
    /// * A value given directly as an argument has to be a number. Booleans and
    ///   texts that read as a number are converted, any other text is an error
    ///   and an argument left out, as in `AVERAGE(1,,3)`, is 0.
    pub(crate) fn for_each_value<F>(
        &mut self,
        args: &[Node],
        cell: CellReferenceIndex,
        f: F,
    ) -> Result<(), CalcResult>
    where
        F: FnMut(f64),
    {
        self.for_each_value_in(args, cell, ValuesThatCount::Numbers, f)
    }

    /// The same for the functions whose name ends in A, like STDEVA or MAXA. In
    /// references they also count booleans, and texts as 0.
    pub(crate) fn for_each_value_a<F>(
        &mut self,
        args: &[Node],
        cell: CellReferenceIndex,
        f: F,
    ) -> Result<(), CalcResult>
    where
        F: FnMut(f64),
    {
        self.for_each_value_in(args, cell, ValuesThatCount::AllInReferences, f)
    }

    fn for_each_value_in<F>(
        &mut self,
        args: &[Node],
        cell: CellReferenceIndex,
        values: ValuesThatCount,
        mut f: F,
    ) -> Result<(), CalcResult>
    where
        F: FnMut(f64),
    {
        for arg in args {
            match self.evaluate_reference_or_union(arg, cell) {
                CalcResult::Number(value) => f(value),
                CalcResult::Boolean(value) => f(f64::from(u8::from(value))),
                CalcResult::String(value) => match self.cast_number(&value) {
                    Some(value) => f(value),
                    None => {
                        return Err(CalcResult::new_error(
                            Error::VALUE,
                            cell,
                            "Argument cannot be cast into number".to_string(),
                        ));
                    }
                },
                CalcResult::EmptyArg => f(0.0),
                CalcResult::Array(array) => {
                    for value in array.into_iter().flatten() {
                        match value {
                            ArrayNode::Number(value) => f(value),
                            ArrayNode::String(_)
                                if values == ValuesThatCount::AllInReferencesAndTexts =>
                            {
                                f(0.0)
                            }
                            ArrayNode::Error(error) => {
                                return Err(CalcResult::Error {
                                    error,
                                    origin: cell,
                                    message: "Error in array".to_string(),
                                });
                            }
                            ArrayNode::String(_) | ArrayNode::Boolean(_) | ArrayNode::Empty => {}
                        }
                    }
                }
                CalcResult::Range { left, right } => {
                    self.for_each_value_in_range(left, right, cell, values, &mut f)?;
                }
                CalcResult::Union(areas) => {
                    for area in areas {
                        self.for_each_value_in_range(area.left, area.right, cell, values, &mut f)?;
                    }
                }
                error @ CalcResult::Error { .. } => return Err(error),
                CalcResult::EmptyCell | CalcResult::Lambda(_) => {}
            }
        }
        Ok(())
    }

    fn for_each_value_in_range<F>(
        &mut self,
        left: CellReferenceIndex,
        right: CellReferenceIndex,
        cell: CellReferenceIndex,
        values: ValuesThatCount,
        f: &mut F,
    ) -> Result<(), CalcResult>
    where
        F: FnMut(f64),
    {
        if left.sheet != right.sheet {
            return Err(CalcResult::new_error(
                Error::VALUE,
                cell,
                "Ranges are in different sheets".to_string(),
            ));
        }
        // A whole column or row is walked only as far as the used area.
        let (last_row, last_column) = self
            .clip_to_used_area(left.sheet, left.row, left.column, right.row, right.column)
            .map_err(|message| CalcResult::new_error(Error::ERROR, cell, message))?;
        for row in left.row..=last_row {
            for column in left.column..=last_column {
                match self.evaluate_cell(CellReferenceIndex {
                    sheet: left.sheet,
                    row,
                    column,
                }) {
                    CalcResult::Number(value) => f(value),
                    error @ CalcResult::Error { .. } => return Err(error),
                    CalcResult::Boolean(value) if values != ValuesThatCount::Numbers => {
                        f(f64::from(u8::from(value)))
                    }
                    CalcResult::String(_) if values != ValuesThatCount::Numbers => f(0.0),
                    _ => {}
                }
            }
        }
        Ok(())
    }

    pub(crate) fn fn_average(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        if args.is_empty() {
            return CalcResult::new_args_number_error(cell);
        }
        let mut count = 0.0;
        let mut sum = ExcelSum::default();
        if let Err(e) = self.for_each_value(args, cell, |f| {
            count += 1.0;
            sum.add(f);
        }) {
            return e;
        }

        if count == 0.0 {
            return CalcResult::Error {
                error: Error::DIV,
                origin: cell,
                message: "Division by Zero".to_string(),
            };
        }
        CalcResult::Number(sum.total() / count)
    }

    pub(crate) fn fn_averagea(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        if args.is_empty() {
            return CalcResult::new_args_number_error(cell);
        }
        let mut count = 0.0;
        let mut sum = ExcelSum::default();
        let values = ValuesThatCount::AllInReferencesAndTexts;
        if let Err(e) = self.for_each_value_in(args, cell, values, |f| {
            count += 1.0;
            sum.add(f);
        }) {
            return e;
        }
        if count == 0.0 {
            return CalcResult::Error {
                error: Error::DIV,
                origin: cell,
                message: "Division by Zero".to_string(),
            };
        }
        CalcResult::Number(sum.total() / count)
    }

    pub(crate) fn fn_count(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        // A union of references, `(A1:A3,C1:C3)`, is taken area by area
        let args = self.union_areas_as_arguments(args, cell);
        let args: &[Node] = &args;
        if args.is_empty() {
            return CalcResult::new_args_number_error(cell);
        }
        let mut result = 0.0;
        for arg in args {
            match self.evaluate_node_with_reference(arg, cell) {
                // An argument left out, as in `COUNT(1,)`, counts
                CalcResult::Number(_) | CalcResult::Boolean(_) | CalcResult::EmptyArg => {
                    result += 1.0;
                }
                CalcResult::String(s) if self.cast_number(&s).is_some() => {
                    result += 1.0;
                }
                CalcResult::Array(array) => {
                    result += array
                        .iter()
                        .flatten()
                        .filter(|value| matches!(value, ArrayNode::Number(_)))
                        .count() as f64;
                }
                CalcResult::Range { left, right } => {
                    if left.sheet != right.sheet {
                        return CalcResult::new_error(
                            Error::VALUE,
                            cell,
                            "Ranges are in different sheets".to_string(),
                        );
                    }
                    // A whole column or row is walked only over the used area
                    let (last_row, last_column) = match self.clip_to_used_area(
                        left.sheet,
                        left.row,
                        left.column,
                        right.row,
                        right.column,
                    ) {
                        Ok(corner) => corner,
                        Err(message) => return CalcResult::new_error(Error::ERROR, cell, message),
                    };
                    for row in left.row..=last_row {
                        for column in left.column..=last_column {
                            if let CalcResult::Number(_) = self.evaluate_cell(CellReferenceIndex {
                                sheet: left.sheet,
                                row,
                                column,
                            }) {
                                result += 1.0;
                            }
                        }
                    }
                }
                _ => {
                    // Ignore everything else
                }
            };
        }
        CalcResult::Number(result)
    }

    pub(crate) fn fn_counta(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        // A union of references, `(A1:A3,C1:C3)`, is taken area by area
        let args = self.union_areas_as_arguments(args, cell);
        let args: &[Node] = &args;
        if args.is_empty() {
            return CalcResult::new_args_number_error(cell);
        }
        let mut result = 0.0;
        for arg in args {
            match self.evaluate_node_in_context(arg, cell) {
                // An omitted argument (COUNTA(1,)) counts. An empty cell does not.
                CalcResult::EmptyArg => {
                    result += 1.0;
                }
                CalcResult::EmptyCell => {}
                CalcResult::Range { left, right } => {
                    if left.sheet != right.sheet {
                        return CalcResult::new_error(
                            Error::VALUE,
                            cell,
                            "Ranges are in different sheets".to_string(),
                        );
                    }
                    // A whole column or row is walked only over the used area
                    let (last_row, last_column) = match self.clip_to_used_area(
                        left.sheet,
                        left.row,
                        left.column,
                        right.row,
                        right.column,
                    ) {
                        Ok(corner) => corner,
                        Err(message) => return CalcResult::new_error(Error::ERROR, cell, message),
                    };
                    for row in left.row..=last_row {
                        for column in left.column..=last_column {
                            match self.evaluate_cell(CellReferenceIndex {
                                sheet: left.sheet,
                                row,
                                column,
                            }) {
                                CalcResult::EmptyCell | CalcResult::EmptyArg => {}
                                _ => {
                                    result += 1.0;
                                }
                            }
                        }
                    }
                }
                CalcResult::Array(a) => {
                    for row in a {
                        for node in row {
                            if !matches!(node, crate::expressions::parser::ArrayNode::Empty) {
                                result += 1.0;
                            }
                        }
                    }
                }
                _ => {
                    result += 1.0;
                }
            };
        }
        CalcResult::Number(result)
    }

    pub(crate) fn fn_countblank(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        // COUNTBLANK requires only one argument
        if args.len() != 1 {
            return CalcResult::new_args_number_error(cell);
        }
        let mut result = 0.0;
        for arg in args {
            match self.evaluate_node_in_context(arg, cell) {
                CalcResult::EmptyCell | CalcResult::EmptyArg => result += 1.0,
                CalcResult::String(s) if s.is_empty() => result += 1.0,
                CalcResult::Range { left, right } => {
                    if left.sheet != right.sheet {
                        return CalcResult::new_error(
                            Error::VALUE,
                            cell,
                            "Ranges are in different sheets".to_string(),
                        );
                    }
                    // A whole column or row is walked only over the used area
                    let (last_row, last_column) = match self.clip_to_used_area(
                        left.sheet,
                        left.row,
                        left.column,
                        right.row,
                        right.column,
                    ) {
                        Ok(corner) => corner,
                        Err(message) => return CalcResult::new_error(Error::ERROR, cell, message),
                    };
                    // The cells outside the used area are all blank
                    let cells =
                        |rows: i32, columns: i32| rows.max(0) as f64 * columns.max(0) as f64;
                    result += cells(right.row - left.row + 1, right.column - left.column + 1)
                        - cells(last_row - left.row + 1, last_column - left.column + 1);
                    for row in left.row..=last_row {
                        for column in left.column..=last_column {
                            match self.evaluate_cell(CellReferenceIndex {
                                sheet: left.sheet,
                                row,
                                column,
                            }) {
                                CalcResult::EmptyCell | CalcResult::EmptyArg => result += 1.0,
                                CalcResult::String(s) if s.is_empty() => result += 1.0,
                                _ => {}
                            }
                        }
                    }
                }
                _ => {}
            };
        }
        CalcResult::Number(result)
    }

    pub(crate) fn fn_avedev(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        if args.is_empty() {
            return CalcResult::new_args_number_error(cell);
        }

        let mut values: Vec<f64> = Vec::new();
        if let Err(e) = self.for_each_value(args, cell, |f| values.push(f)) {
            return e;
        }

        if values.is_empty() {
            return CalcResult::new_error(
                Error::NUM,
                cell,
                "AVEDEV with no numeric data".to_string(),
            );
        }

        let n = values.len() as f64;
        let mean = values.iter().sum::<f64>() / n;

        let mut sum_abs_dev = 0.0;
        for v in &values {
            sum_abs_dev += (v - mean).abs();
        }

        CalcResult::Number(sum_abs_dev / n)
    }

    pub(crate) fn fn_median(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        if args.is_empty() {
            return CalcResult::new_args_number_error(cell);
        }

        let mut values: Vec<f64> = Vec::new();
        if let Err(e) = self.for_each_value(args, cell, |f| values.push(f)) {
            return e;
        }

        if values.is_empty() {
            return CalcResult::Error {
                error: Error::NUM,
                origin: cell,
                message: "No numeric values for MEDIAN".to_string(),
            };
        }

        values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));

        let n = values.len();
        let median = if n % 2 == 1 {
            // odd
            values[n / 2]
        } else {
            // even: average of the two middle values
            let a = values[(n / 2) - 1];
            let b = values[n / 2];
            (a + b) / 2.0
        };

        CalcResult::Number(median)
    }

    pub(crate) fn fn_harmean(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        if args.is_empty() {
            return CalcResult::new_args_number_error(cell);
        }

        let mut values: Vec<f64> = Vec::new();
        if let Err(e) = self.for_each_value(args, cell, |f| values.push(f)) {
            return e;
        }

        if values.is_empty() {
            return CalcResult::Error {
                error: Error::NA,
                origin: cell,
                message: "No numeric values for HARMEAN".to_string(),
            };
        }

        // Excel HARMEAN: all values must be > 0
        if values.iter().any(|&v| v <= 0.0) {
            return CalcResult::Error {
                error: Error::NUM,
                origin: cell,
                message: "HARMEAN requires strictly positive values".to_string(),
            };
        }

        let n = values.len() as f64;
        let sum_recip: f64 = values.iter().map(|v| 1.0 / v).sum();

        if sum_recip == 0.0 {
            return CalcResult::Error {
                error: Error::DIV,
                origin: cell,
                message: "Division by Zero".to_string(),
            };
        }

        CalcResult::Number(n / sum_recip)
    }

    pub(crate) fn fn_mina(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        if args.is_empty() {
            return CalcResult::new_args_number_error(cell);
        }
        let mut mina: Option<f64> = None;
        if let Err(e) = self.for_each_value_a(args, cell, |f| {
            if let Some(m) = mina {
                mina = Some(m.min(f));
            } else {
                mina = Some(f);
            }
        }) {
            return e;
        }
        CalcResult::Number(mina.unwrap_or(0.0))
    }

    pub(crate) fn fn_maxa(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        if args.is_empty() {
            return CalcResult::new_args_number_error(cell);
        }
        let mut maxa: Option<f64> = None;
        if let Err(e) = self.for_each_value_a(args, cell, |f| {
            if let Some(m) = maxa {
                maxa = Some(m.max(f));
            } else {
                maxa = Some(f);
            }
        }) {
            return e;
        }
        CalcResult::Number(maxa.unwrap_or(0.0))
    }

    pub(crate) fn fn_skew(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        // Sample skewness (Excel SKEW)
        if args.is_empty() {
            return CalcResult::new_args_number_error(cell);
        }

        let mut values: Vec<f64> = Vec::new();
        if let Err(e) = self.for_each_value(args, cell, |f| values.push(f)) {
            return e;
        }

        let n = values.len();
        if n < 3 {
            return CalcResult::Error {
                error: Error::DIV,
                origin: cell,
                message: "SKEW requires at least 3 data points".to_string(),
            };
        }

        let n_f = n as f64;
        let mean = values.iter().sum::<f64>() / n_f;

        let mut m2 = 0.0;
        for &x in &values {
            let d = x - mean;
            m2 += d * d;
        }

        if m2 == 0.0 {
            return CalcResult::Error {
                error: Error::DIV,
                origin: cell,
                message: "Zero variance in SKEW".to_string(),
            };
        }

        let s = (m2 / (n_f - 1.0)).sqrt();

        let mut sum_cubed = 0.0;
        for &x in &values {
            let z = (x - mean) / s;
            sum_cubed += z * z * z;
        }

        let skew = (n_f / ((n_f - 1.0) * (n_f - 2.0))) * sum_cubed;
        CalcResult::Number(skew)
    }

    pub(crate) fn fn_skew_p(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        // Population skewness (Excel SKEW.P)
        if args.is_empty() {
            return CalcResult::new_args_number_error(cell);
        }

        let mut values: Vec<f64> = Vec::new();
        if let Err(e) = self.for_each_value(args, cell, |f| values.push(f)) {
            return e;
        }

        let n = values.len();
        if n < 3 {
            return CalcResult::Error {
                error: Error::DIV,
                origin: cell,
                message: "SKEW.P requires at least 3 data points".to_string(),
            };
        }

        let n_f = n as f64;
        let mean = values.iter().sum::<f64>() / n_f;

        let mut m2 = 0.0;
        for &x in &values {
            let d = x - mean;
            m2 += d * d;
        }

        if m2 == 0.0 {
            return CalcResult::Error {
                error: Error::DIV,
                origin: cell,
                message: "Zero variance in SKEW.P".to_string(),
            };
        }

        let sigma = (m2 / n_f).sqrt();

        let mut sum_cubed = 0.0;
        for &x in &values {
            let z = (x - mean) / sigma;
            sum_cubed += z * z * z;
        }

        let skew_p = sum_cubed / n_f;
        CalcResult::Number(skew_p)
    }

    pub(crate) fn fn_kurt(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        if args.is_empty() {
            return CalcResult::new_args_number_error(cell);
        }

        let mut values: Vec<f64> = Vec::new();
        if let Err(e) = self.for_each_value(args, cell, |f| values.push(f)) {
            return e;
        }

        let n = values.len();
        if n < 4 {
            return CalcResult::Error {
                error: Error::DIV,
                origin: cell,
                message: "KURT requires at least 4 data points".to_string(),
            };
        }

        let n_f = n as f64;
        let mean = values.iter().sum::<f64>() / n_f;

        let mut m2 = 0.0;
        for &x in &values {
            let d = x - mean;
            m2 += d * d;
        }

        if m2 == 0.0 {
            return CalcResult::Error {
                error: Error::DIV,
                origin: cell,
                message: "Zero variance in KURT".to_string(),
            };
        }

        let s = (m2 / (n_f - 1.0)).sqrt();

        let mut sum_fourth = 0.0;
        for &x in &values {
            let z = (x - mean) / s;
            sum_fourth += z * z * z * z;
        }

        let term1 = (n_f * (n_f + 1.0)) / ((n_f - 1.0) * (n_f - 2.0) * (n_f - 3.0)) * sum_fourth;
        let term2 = 3.0 * (n_f - 1.0) * (n_f - 1.0) / ((n_f - 2.0) * (n_f - 3.0));

        let kurt = term1 - term2;
        CalcResult::Number(kurt)
    }

    pub(crate) fn fn_large(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        if args.len() != 2 {
            return CalcResult::new_args_number_error(cell);
        }
        // The array can be a union of references, `(A1:A3,C1:C3)`
        let values = match self.evaluate_node_or_union(&args[0], cell) {
            CalcResult::Union(areas) => match self.values_from_union(&areas) {
                Ok(v) => v,
                Err(e) => return e,
            },
            error @ CalcResult::Error { .. } => return error,
            CalcResult::Array(array) => match self.values_from_array(array) {
                Ok(v) => v,
                // An error in the array is the result
                Err(error) => {
                    return CalcResult::Error {
                        error,
                        origin: cell,
                        message: "Error in array".to_string(),
                    }
                }
            },
            // A reference to an empty cell has no numbers
            CalcResult::EmptyCell => vec![],
            CalcResult::Range { left, right } => {
                match self.values_from_used_range(left, right, cell) {
                    Ok(v) => v,
                    Err(e) => return e,
                }
            }
            CalcResult::Boolean(value) => {
                if !matches!(args[0], Node::ReferenceKind { .. }) {
                    vec![Some(if value { 1.0 } else { 0.0 })]
                } else {
                    return CalcResult::Error {
                        error: Error::NUM,
                        origin: cell,
                        message: "Unsupported argument type".to_string(),
                    };
                }
            }
            CalcResult::Number(value) => {
                if !matches!(args[0], Node::ReferenceKind { .. }) {
                    vec![Some(value)]
                } else {
                    return CalcResult::Error {
                        error: Error::NUM,
                        origin: cell,
                        message: "Unsupported argument type".to_string(),
                    };
                }
            }
            CalcResult::String(value) => {
                if !matches!(args[0], Node::ReferenceKind { .. }) {
                    if let Some(parsed) = self.cast_number(&value) {
                        vec![Some(parsed)]
                    } else {
                        return CalcResult::Error {
                            error: Error::VALUE,
                            origin: cell,
                            message: "Unsupported argument type".to_string(),
                        };
                    }
                } else {
                    return CalcResult::Error {
                        error: Error::NUM,
                        origin: cell,
                        message: "Unsupported argument type".to_string(),
                    };
                }
            }
            _ => {
                return CalcResult::Error {
                    error: Error::NIMPL,
                    origin: cell,
                    message: "Unsupported argument type".to_string(),
                }
            }
        };
        // Excel compares k with 1 and with the count before it rounds. LARGE
        // then ceilings k, which is SMALL at count + 1 - k. TRUE is 1, so
        // FALSE (0) is #NUM!, and numeric text such as "2" is accepted.
        // NaN fails every comparison, so reject it here instead of casting it
        // to an index.
        let k = match self.get_number(&args[1], cell) {
            Ok(f) => f,
            Err(s) => return s,
        };
        if k.is_nan() || k < 1.0 {
            return CalcResult::Error {
                error: Error::NUM,
                origin: cell,
                message: "K must be >= 1".to_string(),
            };
        }
        let mut numeric_values: Vec<f64> = values.into_iter().flatten().collect();
        if numeric_values.is_empty() {
            return CalcResult::Error {
                error: Error::NUM,
                origin: cell,
                message: "No numeric values for LARGE".to_string(),
            };
        }
        if k > numeric_values.len() as f64 {
            return CalcResult::Error {
                error: Error::NUM,
                origin: cell,
                message: "K is larger than the number of data points".to_string(),
            };
        }
        numeric_values.sort_by(|a, b| b.partial_cmp(a).unwrap_or(Ordering::Equal));
        let k_usize = k.ceil() as usize;
        CalcResult::Number(numeric_values[k_usize - 1])
    }

    pub(crate) fn fn_small(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        if args.len() != 2 {
            return CalcResult::new_args_number_error(cell);
        }

        // The array can be a union of references, `(A1:A3,C1:C3)`
        let values = match self.evaluate_node_or_union(&args[0], cell) {
            CalcResult::Union(areas) => match self.values_from_union(&areas) {
                Ok(v) => v,
                Err(e) => return e,
            },
            error @ CalcResult::Error { .. } => return error,
            CalcResult::Array(array) => match self.values_from_array(array) {
                Ok(v) => v,
                // An error in the array is the result
                Err(error) => {
                    return CalcResult::Error {
                        error,
                        origin: cell,
                        message: "Error in array".to_string(),
                    }
                }
            },
            // A reference to an empty cell has no numbers
            CalcResult::EmptyCell => vec![],
            CalcResult::Range { left, right } => {
                match self.values_from_used_range(left, right, cell) {
                    Ok(v) => v,
                    Err(e) => return e,
                }
            }
            CalcResult::Boolean(value) => {
                if !matches!(args[0], Node::ReferenceKind { .. }) {
                    vec![Some(if value { 1.0 } else { 0.0 })]
                } else {
                    return CalcResult::Error {
                        error: Error::NUM,
                        origin: cell,
                        message: "Unsupported argument type".to_string(),
                    };
                }
            }
            CalcResult::Number(value) => {
                if !matches!(args[0], Node::ReferenceKind { .. }) {
                    vec![Some(value)]
                } else {
                    return CalcResult::Error {
                        error: Error::NUM,
                        origin: cell,
                        message: "Unsupported argument type".to_string(),
                    };
                }
            }
            CalcResult::String(value) => {
                if !matches!(args[0], Node::ReferenceKind { .. }) {
                    if let Some(parsed) = self.cast_number(&value) {
                        vec![Some(parsed)]
                    } else {
                        return CalcResult::Error {
                            error: Error::VALUE,
                            origin: cell,
                            message: "Unsupported argument type".to_string(),
                        };
                    }
                } else {
                    return CalcResult::Error {
                        error: Error::NUM,
                        origin: cell,
                        message: "Unsupported argument type".to_string(),
                    };
                }
            }
            _ => {
                return CalcResult::Error {
                    error: Error::NIMPL,
                    origin: cell,
                    message: "Unsupported argument type".to_string(),
                }
            }
        };

        // Same bounds as LARGE, checked before rounding. SMALL then cuts k
        // down toward zero. See `fn_large` for TRUE, FALSE, and numeric text.
        let k = match self.get_number(&args[1], cell) {
            Ok(f) => f,
            Err(s) => return s,
        };
        if k.is_nan() || k < 1.0 {
            return CalcResult::Error {
                error: Error::NUM,
                origin: cell,
                message: "K must be >= 1".to_string(),
            };
        }

        let mut numeric_values: Vec<f64> = values.into_iter().flatten().collect();
        if numeric_values.is_empty() {
            return CalcResult::Error {
                error: Error::NUM,
                origin: cell,
                message: "No numeric values for SMALL".to_string(),
            };
        }
        if k > numeric_values.len() as f64 {
            return CalcResult::Error {
                error: Error::NUM,
                origin: cell,
                message: "K is larger than the number of data points".to_string(),
            };
        }

        // For SMALL, sort ascending
        numeric_values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));

        let k_usize = k.trunc() as usize;
        CalcResult::Number(numeric_values[k_usize - 1])
    }
}
