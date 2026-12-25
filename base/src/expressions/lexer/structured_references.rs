// Grammar:
// structured references -> table_name "[" arguments "]"
//  arguments -> table_reference | "["specifier"]"  "," table_reference
//  specifier > "#All"      |
//              "#This Row" |
//              "#Data"     |
//              "#Headers"  |
//              "#Totals"
// table_reference -> column_reference | range_reference
// column reference -> column_name | "["column_name"]"
// range_reference -> column_reference":"column_reference

use crate::expressions::token::TokenType;
use crate::expressions::token::{TableReference, TableSpecifier};

use super::Result;
use super::{Lexer, LexerError};

/// What there is between a pair of brackets inside a structured reference
enum Item {
    Specifier(TableSpecifier),
    Column(String),
}

impl<'a> Lexer<'a> {
    fn structured_reference_error(&self) -> LexerError {
        LexerError {
            position: self.position,
            message: "Invalid structured reference".to_string(),
        }
    }

    /// Consumes `c`, and the white space before it
    fn expect_after_space(&mut self, c: char) -> Result<()> {
        self.consume_whitespace();
        if self.peek_char() != Some(c) {
            return Err(self.structured_reference_error());
        }
        self.position += 1;
        Ok(())
    }

    /// Reads up to the next closing bracket, and consumes it. In the name of
    /// a column, a single quote says that the next character is part of it.
    fn consume_table_item(&mut self) -> Result<Item> {
        let is_specifier = self.peek_char() == Some('#');
        let mut text = String::new();
        loop {
            let Some(mut c) = self.peek_char() else {
                return Err(self.structured_reference_error());
            };
            self.position += 1;
            if c == ']' {
                break;
            }
            if c == '\'' {
                c = match self.peek_char() {
                    Some(escaped) => escaped,
                    None => return Err(self.structured_reference_error()),
                };
                self.position += 1;
            }
            text.push(c);
        }
        if !is_specifier {
            return Ok(Item::Column(text));
        }
        let specifiers = [
            ("#This Row", TableSpecifier::ThisRow),
            ("#All", TableSpecifier::All),
            ("#Data", TableSpecifier::Data),
            ("#Headers", TableSpecifier::Headers),
            ("#Totals", TableSpecifier::Totals),
        ];
        for (name, specifier) in specifiers {
            if text.trim_end().eq_ignore_ascii_case(name) {
                return Ok(Item::Specifier(specifier));
            }
        }
        Err(self.structured_reference_error())
    }

    /// Possibilities:
    ///  1. MyTable[#Totals] or MyTable[#This Row]
    ///  2. MyTable[MyColumn]
    ///  3. MyTable[[My Column]]
    ///  4. MyTable[[#This Row], [My Column]]
    ///  5. MyTable[[#Totals], [MyColumn]]
    ///  6. MyTable[[#This Row], [Jan]:[Dec]]
    ///  7. MyTable[]
    ///  8. MyTable[[#Headers], [#Data], [MyColumn]]
    ///  9. MyTable[[#Data], [#Totals], [MyColumn]]
    ///
    /// There may be white space around every pair of brackets.
    ///
    /// Invalid:
    /// * MyTable[#Totals, [Jan]:[March]] => MyTable[[#Totals], [Jan]:[March]]
    //
    // NOTES:
    // * MyTable[[#Totals]] is translated into MyTable[#Totals]
    // * Excel shows '@' instead of '#This Row':
    //     MyTable[[#This Row], [Jan]:[Dec]] => MyTable[@[Jan]:[Dec]]
    //   But this is only a UI thing that we will ignore for now.
    pub(crate) fn consume_structured_reference(&mut self, table_name: &str) -> Result<TokenType> {
        self.expect_after_space('[')?;
        let start = self.position;
        self.consume_whitespace();
        let mut specifier = None;
        let mut table_reference = None;
        match self.peek_char() {
            // MyTable[]: the same as MyTable[#Data]
            Some(']') => self.position += 1,
            Some('[') => loop {
                self.expect_after_space('[')?;
                match self.consume_table_item()? {
                    Item::Specifier(item) => {
                        // Excel allows only two combinations of items: [#Headers],[#Data] and [#Data],[#Totals], in any order
                        specifier = Some(match (specifier, item) {
                            (None, item) => item,
                            (Some(TableSpecifier::Headers), TableSpecifier::Data)
                            | (Some(TableSpecifier::Data), TableSpecifier::Headers) => {
                                TableSpecifier::HeadersData
                            }
                            (Some(TableSpecifier::Data), TableSpecifier::Totals)
                            | (Some(TableSpecifier::Totals), TableSpecifier::Data) => {
                                TableSpecifier::DataTotals
                            }
                            _ => return Err(self.structured_reference_error()),
                        });
                    }
                    Item::Column(left) => {
                        // [Column Name] or [Column Name]:[Column Name]
                        self.consume_whitespace();
                        table_reference = Some(if self.peek_char() == Some(':') {
                            self.position += 1;
                            self.expect_after_space('[')?;
                            let Item::Column(right) = self.consume_table_item()? else {
                                return Err(self.structured_reference_error());
                            };
                            TableReference::RangeReference((left, right))
                        } else {
                            TableReference::ColumnReference(left)
                        });
                    }
                }
                self.consume_whitespace();
                if table_reference.is_some() || self.peek_char() == Some(']') {
                    self.expect_after_space(']')?;
                    break;
                }
                if self.next_token() != TokenType::Comma {
                    return Err(self.structured_reference_error());
                }
            },
            // MyTable[#Totals]
            Some('#') => {
                if let Item::Specifier(item) = self.consume_table_item()? {
                    specifier = Some(item);
                }
            }
            // MyTable[MyColumn]
            _ => {
                self.position = start;
                if let Item::Column(name) = self.consume_table_item()? {
                    table_reference = Some(TableReference::ColumnReference(name));
                }
            }
        }
        Ok(TokenType::StructuredReference {
            table_name: table_name.to_string(),
            specifier,
            table_reference,
        })
    }

    /// Reads a structured reference written without the table name (`[Amount]`,
    /// `[[#This Row],[Amount]]`), whose opening '[' was just read, as one to
    /// the table `table_name`.
    pub(crate) fn consume_unqualified_structured_reference(
        &mut self,
        table_name: &str,
    ) -> TokenType {
        self.position -= 1;
        match self.consume_structured_reference(table_name) {
            Ok(token) => token,
            Err(error) => TokenType::Illegal(error),
        }
    }
}
