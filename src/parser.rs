//! 解析语句和花括号块，按运算符优先级构建表达式树。

use std::{collections::HashSet, sync::Arc};

use crate::{
    Error, ErrorKind, Location, MAX_NESTING, Value,
    lexer::{Token, TokenKind},
    syntax::{
        Binary, Binding, Block, Branch, Expression, ExpressionId, ExpressionKind, Statement,
        StatementKind, Tree, Unary,
    },
    value::Data,
};

pub(crate) fn parse(token_list: Vec<Token>, name: &Arc<str>) -> Result<Tree, Error> {
    let mut parser = Parser {
        token_list,
        name,
        cursor: 0,
        expression_list: vec![],
        depth: 0,
    };
    let root = parser.sequence()?;
    Ok(Tree {
        expression_list: parser.expression_list,
        root,
    })
}

struct Parser<'a> {
    token_list: Vec<Token>,
    name: &'a Arc<str>,
    cursor: usize,
    expression_list: Vec<Expression>,
    depth: usize,
}

impl Parser<'_> {
    fn token(&self) -> &Token {
        &self.token_list[self.cursor]
    }
    fn advance(&mut self) {
        self.cursor += 1;
    }
    fn is_token(&self, kind: &TokenKind) -> bool {
        &self.token().kind == kind
    }
    fn take(&mut self, kind: &TokenKind) -> bool {
        if self.is_token(kind) {
            self.advance();
            true
        } else {
            false
        }
    }
    fn expect(&mut self, kind: &TokenKind, message: &str) -> Result<(), Error> {
        if self.take(kind) {
            Ok(())
        } else {
            Err(self.error(message))
        }
    }
    fn identifier(&mut self, message: &str) -> Result<Arc<str>, Error> {
        let TokenKind::Name(name) = &self.token().kind else {
            return Err(self.error(message));
        };
        let name = name.clone();
        self.advance();
        Ok(name)
    }
    fn binding(&mut self, message: &str) -> Result<Binding, Error> {
        let at = self.token().at;
        let name = self.identifier(message)?;
        Ok(Binding { name, at })
    }
    fn error(&self, message: &str) -> Error {
        self.error_at(self.token().at, message)
    }
    fn error_at(&self, at: Location, message: impl Into<String>) -> Error {
        Error::new(ErrorKind::Syntax, self.name, at, message)
    }
    fn add_expression(&mut self, at: Location, kind: ExpressionKind) -> ExpressionId {
        let expression_id = self.expression_list.len();
        self.expression_list.push(Expression { kind, at });
        expression_id
    }
    fn sequence(&mut self) -> Result<Block, Error> {
        let mut body = vec![];
        while !matches!(
            self.token().kind,
            TokenKind::EndOfFile | TokenKind::RightBrace
        ) {
            if self.take(&TokenKind::Semicolon) {
                continue;
            }
            body.push(self.statement()?);
        }
        Ok(body)
    }
    fn block(&mut self, message: &str) -> Result<Block, Error> {
        self.expect(&TokenKind::LeftBrace, message)?;
        let body = self.sequence()?;
        self.expect(&TokenKind::RightBrace, "expected '}' after block")?;
        Ok(body)
    }
    fn condition(&mut self, message: &str) -> Result<ExpressionId, Error> {
        self.expect(&TokenKind::LeftParen, message)?;
        self.parse_inner_expression(TokenKind::RightParen)
    }
    fn statement(&mut self) -> Result<Statement, Error> {
        let at = self.token().at;
        let kind = match self.token().kind {
            TokenKind::Fn => self.function_statement(false)?,
            TokenKind::Export => self.export_statement()?,
            TokenKind::Import => self.import_statement()?,
            TokenKind::If => {
                self.advance();
                return self.conditional(at);
            }
            TokenKind::While => {
                self.advance();
                StatementKind::While {
                    condition: self.condition("expected '(' after 'while'")?,
                    body: self.block("expected '{' after while condition")?,
                }
            }
            TokenKind::For => self.for_statement()?,
            TokenKind::Break => {
                self.advance();
                self.expect(&TokenKind::Semicolon, "expected ';' after 'break'")?;
                StatementKind::Break
            }
            TokenKind::Continue => {
                self.advance();
                self.expect(&TokenKind::Semicolon, "expected ';' after 'continue'")?;
                StatementKind::Continue
            }
            TokenKind::Return => self.return_statement()?,
            _ => return self.assign_or_call_statement(at),
        };
        Ok(Statement { kind, at })
    }

    fn function_statement(&mut self, should_export: bool) -> Result<StatementKind, Error> {
        let function_at = self.token().at;
        self.advance();
        let binding = self.binding("expected a function name")?;
        let value = self.function_with_name(function_at, binding.name.clone())?;
        if should_export {
            Ok(StatementKind::Export(binding, Some(value)))
        } else {
            Ok(StatementKind::Assign {
                place: self.add_expression(binding.at, ExpressionKind::Variable(binding.name)),
                operator: None,
                value,
            })
        }
    }

    fn export_statement(&mut self) -> Result<StatementKind, Error> {
        self.advance();
        if self.is_token(&TokenKind::Fn) {
            return self.function_statement(true);
        }
        let name = self.binding("expected the name to export")?;
        let value = if self.take(&TokenKind::Assign) {
            Some(self.expression(0)?)
        } else {
            None
        };
        self.expect(&TokenKind::Semicolon, "expected ';' after export")?;
        Ok(StatementKind::Export(name, value))
    }

    fn import_statement(&mut self) -> Result<StatementKind, Error> {
        self.advance();
        let module = self.binding("expected a module name")?;
        let alias = if self.take(&TokenKind::As) {
            self.binding("expected an alias after 'as'")?
        } else {
            module.clone()
        };
        self.expect(&TokenKind::Semicolon, "expected ';' after import")?;
        Ok(StatementKind::Import {
            module: module.name,
            alias,
        })
    }

    fn for_statement(&mut self) -> Result<StatementKind, Error> {
        self.advance();
        self.expect(&TokenKind::LeftParen, "expected '(' after 'for'")?;
        let first = self.binding("expected a loop variable")?;
        let second = if self.take(&TokenKind::Comma) {
            let binding = self.binding("expected a second loop variable after ','")?;
            if binding.name == first.name {
                return Err(self.error_at(
                    binding.at,
                    format!("duplicate loop variable '{}'", binding.name),
                ));
            }
            Some(binding)
        } else {
            None
        };
        let in_message = if second.is_some() {
            "expected 'in' after loop variables"
        } else {
            "expected 'in' after loop variable"
        };
        self.expect(&TokenKind::In, in_message)?;
        let iterable = self.expression(0)?;
        self.expect(&TokenKind::RightParen, "expected ')' after for iterable")?;
        Ok(StatementKind::For {
            first,
            second,
            iterable,
            body: self.block("expected '{' after for header")?,
        })
    }

    fn return_statement(&mut self) -> Result<StatementKind, Error> {
        self.advance();
        let value = if matches!(
            self.token().kind,
            TokenKind::Semicolon | TokenKind::RightBrace | TokenKind::EndOfFile
        ) {
            None
        } else {
            Some(self.expression(0)?)
        };
        self.expect(&TokenKind::Semicolon, "expected ';' after 'return'")?;
        Ok(StatementKind::Return(value))
    }

    fn assign_or_call_statement(&mut self, at: Location) -> Result<Statement, Error> {
        let place = self.expression(0)?;
        let operator = match self.token().kind {
            TokenKind::Assign => None,
            TokenKind::AddAssign => Some(Binary::Add),
            TokenKind::SubtractAssign => Some(Binary::Subtract),
            TokenKind::MultiplyAssign => Some(Binary::Multiply),
            TokenKind::DivideAssign => Some(Binary::Divide),
            TokenKind::RemainderAssign => Some(Binary::Remainder),
            TokenKind::CoalesceAssign => Some(Binary::Coalesce),
            _ => {
                self.expect(&TokenKind::Semicolon, "expected ';' after statement")?;
                if !matches!(self.skip_group(place), ExpressionKind::Call(..)) {
                    return Err(self.error_at(
                        at,
                        "expression statement must be a call, assignment, or 'return'",
                    ));
                }
                return Ok(Statement {
                    kind: StatementKind::Call(place),
                    at: self.expression_list[place].at,
                });
            }
        };
        self.advance();
        let value = self.expression(0)?;
        self.expect(&TokenKind::Semicolon, "expected ';' after assignment")?;
        Ok(Statement {
            kind: StatementKind::Assign {
                place,
                operator,
                value,
            },
            at,
        })
    }

    fn skip_group(&self, mut expression_id: ExpressionId) -> &ExpressionKind {
        while let ExpressionKind::Group(inner) = self.expression_list[expression_id].kind {
            expression_id = inner;
        }
        &self.expression_list[expression_id].kind
    }

    fn expression(&mut self, min_precedence: u8) -> Result<ExpressionId, Error> {
        if self.depth >= MAX_NESTING {
            return Err(Error::new(
                ErrorKind::Limit,
                self.name,
                self.token().at,
                "expression nesting limit exceeded",
            ));
        }
        self.depth += 1;
        let parse_result = self.pratt(min_precedence);
        self.depth -= 1;
        parse_result
    }
    /// 吸收绑定强度至少为 `min_precedence` 的后续运算符。二元右操作数以 `power + 1` 开始，
    /// 同级运算符因此留给外层循环，从左向右结合。
    fn pratt(&mut self, min_precedence: u8) -> Result<ExpressionId, Error> {
        let mut left = self.prefix()?;
        loop {
            let at = self.token().at;
            if self.take(&TokenKind::LeftParen) {
                let argument_list =
                    self.parse_item_list(TokenKind::RightParen, |parser| parser.expression(0))?;
                left = self.add_expression(at, ExpressionKind::Call(left, argument_list));
            } else if self.take(&TokenKind::LeftBracket) {
                let index = self.parse_inner_expression(TokenKind::RightBracket)?;
                left = self.add_expression(at, ExpressionKind::Index(left, index));
            } else if self.take(&TokenKind::Dot) {
                let key = self.identifier("expected a field name after '.'")?;
                let field = self.add_expression(
                    at,
                    ExpressionKind::Literal(Value::scalar(Data::String(key))),
                );
                left = self.add_expression(at, ExpressionKind::Index(left, field));
            } else if self.is_token(&TokenKind::Pipe) {
                if PIPE_PRECEDENCE < min_precedence {
                    break;
                }
                self.advance();
                let right = self.expression(PIPE_PRECEDENCE + 1)?;
                left = self.add_expression(at, ExpressionKind::Pipe(left, right));
            } else if min_precedence <= CONDITIONAL_PRECEDENCE && self.take(&TokenKind::Question) {
                // 两个分支都能继续解析同级的条件表达式，使 `? :` 右结合。
                let then_value = self.expression(CONDITIONAL_PRECEDENCE)?;
                if self.is_token(&TokenKind::Pipe) {
                    return Err(self.error(
                        "expected ':' in conditional expression. Use parentheses to pipe within a branch, as in 'ok ? (x |> f($)) : y'",
                    ));
                }
                self.expect(&TokenKind::Colon, "expected ':' in conditional expression")?;
                let else_value = self.expression(CONDITIONAL_PRECEDENCE)?;
                left = self.add_expression(
                    at,
                    ExpressionKind::Conditional {
                        condition: left,
                        then_value,
                        else_value,
                    },
                );
            } else if let Some((power, operator)) = infix(&self.token().kind) {
                if power < min_precedence {
                    break;
                }
                if let ExpressionKind::Binary(previous, ..) = self.expression_list[left].kind
                    && let Some(message) = chain_error(previous, operator)
                {
                    return Err(self.error(message));
                }
                self.advance();
                let right = self.expression(power + 1)?;
                left = self.add_expression(at, ExpressionKind::Binary(operator, left, right));
            } else {
                break;
            }
        }
        Ok(left)
    }

    fn prefix(&mut self) -> Result<ExpressionId, Error> {
        let token = self.token().clone();
        if token.kind == TokenKind::EndOfFile {
            return Err(self.error("expected an expression"));
        }
        self.advance();
        let at = token.at;
        let kind = match token.kind {
            TokenKind::Null => ExpressionKind::Literal(Value::NULL),
            TokenKind::True => ExpressionKind::Literal(true.into()),
            TokenKind::False => ExpressionKind::Literal(false.into()),
            TokenKind::Int(integer) => ExpressionKind::Literal(
                i64::try_from(integer)
                    .map_err(|_| self.error_at(at, "integer literal is out of range"))?
                    .into(),
            ),
            TokenKind::Float(float) => ExpressionKind::Literal(float.into()),
            TokenKind::Text(text) => ExpressionKind::Literal(Value::scalar(Data::String(text))),
            TokenKind::Name(name) => ExpressionKind::Variable(name),
            TokenKind::Placeholder => ExpressionKind::Placeholder,
            // 2^63 的正值超出 i64，紧随负号时却恰好能表示 i64::MIN。
            TokenKind::Minus if self.is_token(&TokenKind::Int(1_u64 << 63)) => {
                self.advance();
                ExpressionKind::Literal(i64::MIN.into())
            }
            TokenKind::Minus => {
                ExpressionKind::Unary(Unary::Negate, self.expression(PREFIX_PRECEDENCE)?)
            }
            TokenKind::Not => {
                ExpressionKind::Unary(Unary::Not, self.expression(PREFIX_PRECEDENCE)?)
            }
            TokenKind::LeftParen if self.is_arrow_parameter() => return self.arrow_function(at),
            TokenKind::LeftParen => {
                ExpressionKind::Group(self.parse_inner_expression(TokenKind::RightParen)?)
            }
            TokenKind::LeftBracket => ExpressionKind::List(
                self.parse_item_list(TokenKind::RightBracket, |parser| parser.expression(0))?,
            ),
            TokenKind::LeftBrace => ExpressionKind::Map(self.map()?),
            TokenKind::Fn => {
                return Err(self.error_at(
                    at,
                    "'fn' is only for named functions; use '(...) => ...' for anonymous functions",
                ));
            }
            TokenKind::If => {
                return Err(self.error_at(
                    at,
                    "'if' is a statement and cannot be used as an expression",
                ));
            }
            _ => return Err(self.error_at(at, "expected an expression")),
        };
        Ok(self.add_expression(at, kind))
    }
    /// 当前游标位于 `(` 之后，只扫描可能构成形参列表的词元，若闭合 `)` 后紧跟 `=>` 则按箭头函数解析。
    fn is_arrow_parameter(&self) -> bool {
        let mut index = self.cursor;
        while matches!(
            self.token_list.get(index).map(|token| &token.kind),
            Some(TokenKind::Name(_) | TokenKind::Comma)
        ) {
            index += 1;
        }
        matches!(
            (
                self.token_list.get(index).map(|token| &token.kind),
                self.token_list.get(index + 1).map(|token| &token.kind),
            ),
            (Some(TokenKind::RightParen), Some(TokenKind::FatArrow))
        )
    }
    fn parameter_list(&mut self) -> Result<Vec<Arc<str>>, Error> {
        let mut name_set = HashSet::new();
        self.parse_item_list(TokenKind::RightParen, |parser| {
            let at = parser.token().at;
            let name = parser.identifier("expected a parameter name")?;
            if !name_set.insert(name.clone()) {
                return Err(parser.error_at(at, format!("duplicate function parameter '{name}'")));
            }
            Ok(name)
        })
    }
    fn function_with_name(&mut self, at: Location, name: Arc<str>) -> Result<ExpressionId, Error> {
        self.expect(
            &TokenKind::LeftParen,
            "expected '(' before function parameters",
        )?;
        let parameter_list = self.parameter_list()?;
        let body = self.block("expected '{' after function parameters")?;
        Ok(self.add_expression(
            at,
            ExpressionKind::Function {
                name: Some(name),
                parameter_list,
                body,
            },
        ))
    }
    fn arrow_function(&mut self, at: Location) -> Result<ExpressionId, Error> {
        let parameter_list = self.parameter_list()?;
        self.expect(&TokenKind::FatArrow, "expected '=>' after arrow parameters")?;
        let body = if self.is_token(&TokenKind::LeftBrace) {
            self.block("expected '{' after '=>'")?
        } else {
            let body_at = self.token().at;
            let value = self.expression(0)?;
            vec![Statement {
                kind: StatementKind::Return(Some(value)),
                at: body_at,
            }]
        };
        Ok(self.add_expression(
            at,
            ExpressionKind::Function {
                name: None,
                parameter_list,
                body,
            },
        ))
    }
    fn conditional(&mut self, mut at: Location) -> Result<Statement, Error> {
        let start = at;
        let mut branch_list = Vec::new();
        let otherwise = loop {
            let condition = self.condition("expected '(' after 'if'")?;
            let body = self.block("expected '{' after if condition")?;
            branch_list.push(Branch {
                condition,
                body,
                at,
            });
            if self.take(&TokenKind::Else) {
                if self.is_token(&TokenKind::If) {
                    at = self.token().at;
                    self.advance();
                    continue;
                }
                break self.block("expected '{' after 'else'")?;
            }
            break vec![];
        };
        Ok(Statement {
            kind: StatementKind::If {
                branch_list,
                otherwise,
            },
            at: start,
        })
    }
    fn parse_inner_expression(&mut self, end: TokenKind) -> Result<ExpressionId, Error> {
        let value = self.expression(0)?;
        self.expect(&end, "expected closing delimiter")?;
        Ok(value)
    }
    fn parse_item_list<T>(
        &mut self,
        end: TokenKind,
        mut item: impl FnMut(&mut Self) -> Result<T, Error>,
    ) -> Result<Vec<T>, Error> {
        let mut item_list = vec![];
        while !self.take(&end) {
            item_list.push(item(self)?);
            if !self.take(&TokenKind::Comma) {
                self.expect(&end, "expected ',' or closing delimiter")?;
                break;
            }
        }
        Ok(item_list)
    }
    fn map(&mut self) -> Result<Vec<(Arc<str>, ExpressionId)>, Error> {
        let mut key_set = HashSet::new();
        self.parse_item_list(TokenKind::RightBrace, |parser| {
            let key = match &parser.token().kind {
                TokenKind::Name(text) | TokenKind::Text(text) => text.clone(),
                _ => return Err(parser.error("expected a field name or string key")),
            };
            if !key_set.insert(key.clone()) {
                return Err(parser.error("duplicate map key"));
            }
            parser.advance();
            parser.expect(&TokenKind::Colon, "expected ':' after map key")?;
            Ok((key, parser.expression(0)?))
        })
    }
}

// 绑定强度从低到高。后缀调用、下标和字段访问由 pratt 优先处理。
const PIPE_PRECEDENCE: u8 = 1;
const CONDITIONAL_PRECEDENCE: u8 = 2;
const COALESCE_PRECEDENCE: u8 = 3;
const OR_PRECEDENCE: u8 = 4;
const AND_PRECEDENCE: u8 = 5;
const COMPARISON_PRECEDENCE: u8 = 6;
const RANGE_PRECEDENCE: u8 = 7;
const ADDITIVE_PRECEDENCE: u8 = 8;
const MULTIPLICATIVE_PRECEDENCE: u8 = 9;
const PREFIX_PRECEDENCE: u8 = 10;

fn chain_error(previous: Binary, next: Binary) -> Option<&'static str> {
    use Binary::*;
    match (previous, next) {
        (Range(_), Range(_)) => {
            Some("range operators cannot be chained; write each range with its own start and end")
        }
        (
            Equal | NotEqual | LessThan | LessOrEqual | GreaterThan | GreaterOrEqual | In,
            Equal | NotEqual | LessThan | LessOrEqual | GreaterThan | GreaterOrEqual | In,
        ) => Some(
            "comparisons cannot be chained; use parentheses or combine comparisons with '&&' or '||', for example '0 <= n && n < 10'",
        ),
        _ => None,
    }
}

fn infix(kind: &TokenKind) -> Option<(u8, Binary)> {
    Some(match kind {
        TokenKind::Coalesce => (COALESCE_PRECEDENCE, Binary::Coalesce),
        TokenKind::Or => (OR_PRECEDENCE, Binary::Or),
        TokenKind::And => (AND_PRECEDENCE, Binary::And),
        TokenKind::Equal => (COMPARISON_PRECEDENCE, Binary::Equal),
        TokenKind::NotEqual => (COMPARISON_PRECEDENCE, Binary::NotEqual),
        TokenKind::LessThan => (COMPARISON_PRECEDENCE, Binary::LessThan),
        TokenKind::LessOrEqual => (COMPARISON_PRECEDENCE, Binary::LessOrEqual),
        TokenKind::GreaterThan => (COMPARISON_PRECEDENCE, Binary::GreaterThan),
        TokenKind::GreaterOrEqual => (COMPARISON_PRECEDENCE, Binary::GreaterOrEqual),
        TokenKind::In => (COMPARISON_PRECEDENCE, Binary::In),
        TokenKind::Range => (RANGE_PRECEDENCE, Binary::Range(false)),
        TokenKind::RangeInclusive => (RANGE_PRECEDENCE, Binary::Range(true)),
        TokenKind::Plus => (ADDITIVE_PRECEDENCE, Binary::Add),
        TokenKind::Minus => (ADDITIVE_PRECEDENCE, Binary::Subtract),
        TokenKind::Star => (MULTIPLICATIVE_PRECEDENCE, Binary::Multiply),
        TokenKind::Slash => (MULTIPLICATIVE_PRECEDENCE, Binary::Divide),
        TokenKind::Percent => (MULTIPLICATIVE_PRECEDENCE, Binary::Remainder),
        _ => return None,
    })
}
