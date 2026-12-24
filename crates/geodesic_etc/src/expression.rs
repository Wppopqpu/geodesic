//! Parser and numeric evaluator for the self-contained ETC expression vocabulary.
//!
//! The vocabulary covers the side lengths `a b c`, the angles `A B C`, the
//! derived quantities `s R r S SA SB SC SW omega pi`, the functions
//! `sin cos tan cot sec csc sqrt`, powers, unary minus, the four arithmetic
//! operators, parentheses (and ETC's alternate square brackets), and implicit
//! multiplication such as `2R`, `bc`, or `sinA`.

use std::iter::Peekable;
use std::str::CharIndices;

use crate::EtcError;
use crate::triangle::{FormulaTriangle, ReferenceTriangle};

/// Maximum nesting depth accepted by the parser.
///
/// The limit keeps malformed input from exhausting the stack; the published
/// ETC expressions nest at most a handful of levels.
const MAX_DEPTH: usize = 256;

/// Parses and evaluates one ETC expression component.
///
/// # Errors
/// Returns an error for unsupported symbols, malformed expressions, division by
/// zero, or results that are not finite.
pub fn evaluate(expression: &str, triangle: &ReferenceTriangle) -> Result<f64, EtcError> {
    evaluate_formula(
        expression,
        &FormulaTriangle::new(triangle, crate::Extraversion::Central),
    )
}

pub(crate) fn evaluate_formula(
    expression: &str,
    triangle: &FormulaTriangle,
) -> Result<f64, EtcError> {
    parse(expression)?.evaluate(triangle)
}

pub(crate) fn validate(expression: &str) -> Result<(), EtcError> {
    parse(expression).map(|_| ())
}

fn parse(expression: &str) -> Result<Expr, EtcError> {
    let tokens = tokenize(expression)?;
    if tokens.is_empty() {
        return Err(EtcError::EmptyExpression);
    }
    let mut parser = Parser {
        tokens,
        position: 0,
        depth: 0,
    };
    let parsed = parser.expression()?;
    if let Some(token) = parser.peek() {
        return Err(EtcError::Expected {
            expected: "end of expression",
            found: token.describe(),
        });
    }
    Ok(parsed)
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Number(f64),
    Word(String),
    Plus,
    Minus,
    Star,
    Slash,
    Caret,
    OpenParen,
    CloseParen,
    OpenBracket,
    CloseBracket,
}

impl Token {
    fn describe(&self) -> String {
        match self {
            Self::Number(value) => format!("number {value}"),
            Self::Word(word) => format!("word {word:?}"),
            Self::Plus => "`+`".to_owned(),
            Self::Minus => "`-`".to_owned(),
            Self::Star => "`*`".to_owned(),
            Self::Slash => "`/`".to_owned(),
            Self::Caret => "`^`".to_owned(),
            Self::OpenParen => "`(`".to_owned(),
            Self::CloseParen => "`)`".to_owned(),
            Self::OpenBracket => "`[`".to_owned(),
            Self::CloseBracket => "`]`".to_owned(),
        }
    }
}

fn tokenize(input: &str) -> Result<Vec<Token>, EtcError> {
    let mut tokens = Vec::new();
    let mut characters = input.char_indices().peekable();
    while let Some((offset, character)) = characters.next() {
        if character.is_whitespace() {
            continue;
        }
        let token = match character {
            '+' => Token::Plus,
            '-' => Token::Minus,
            '*' => Token::Star,
            '/' => Token::Slash,
            '^' => Token::Caret,
            '(' => Token::OpenParen,
            ')' => Token::CloseParen,
            '[' => Token::OpenBracket,
            ']' => Token::CloseBracket,
            '0'..='9' | '.' => number(&mut characters, character)?,
            _ if character.is_alphabetic() => word(&mut characters, character),
            _ => {
                return Err(EtcError::UnexpectedCharacter {
                    ch: character,
                    offset,
                });
            }
        };
        tokens.push(token);
    }
    Ok(tokens)
}

fn number(characters: &mut Peekable<CharIndices<'_>>, first: char) -> Result<Token, EtcError> {
    let mut literal = String::from(first);
    while let Some(&(_, next)) = characters.peek() {
        if !(next.is_ascii_digit() || next == '.') {
            break;
        }
        literal.push(next);
        characters.next();
    }
    let value = literal
        .parse::<f64>()
        .map_err(|_| EtcError::InvalidNumber {
            literal: literal.clone(),
        })?;
    Ok(Token::Number(value))
}

fn word(characters: &mut Peekable<CharIndices<'_>>, first: char) -> Token {
    let mut word = String::from(first);
    while let Some(&(_, next)) = characters.peek() {
        if !next.is_alphabetic() {
            break;
        }
        word.push(next);
        characters.next();
    }
    Token::Word(word)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Symbol {
    SideA,
    SideB,
    SideC,
    AngleA,
    AngleB,
    AngleC,
    Semiperimeter,
    Circumradius,
    Inradius,
    Area,
    ConwayA,
    ConwayB,
    ConwayC,
    ConwayOmega,
    BrocardAngle,
}

/// Longest names first so `SA` wins over `S` and `SW` over `S`.
const SYMBOLS: &[(&str, Symbol)] = &[
    ("SA", Symbol::ConwayA),
    ("SB", Symbol::ConwayB),
    ("SC", Symbol::ConwayC),
    ("SW", Symbol::ConwayOmega),
    ("a", Symbol::SideA),
    ("b", Symbol::SideB),
    ("c", Symbol::SideC),
    ("s", Symbol::Semiperimeter),
    ("R", Symbol::Circumradius),
    ("r", Symbol::Inradius),
    ("S", Symbol::Area),
    ("A", Symbol::AngleA),
    ("B", Symbol::AngleB),
    ("C", Symbol::AngleC),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Function {
    Sin,
    Cos,
    Tan,
    Cot,
    Sec,
    Csc,
    Sqrt,
}

impl Function {
    const ALL: [Self; 7] = [
        Self::Sin,
        Self::Cos,
        Self::Tan,
        Self::Cot,
        Self::Sec,
        Self::Csc,
        Self::Sqrt,
    ];

    const fn name(self) -> &'static str {
        match self {
            Self::Sin => "sin",
            Self::Cos => "cos",
            Self::Tan => "tan",
            Self::Cot => "cot",
            Self::Sec => "sec",
            Self::Csc => "csc",
            Self::Sqrt => "sqrt",
        }
    }

    fn from_name(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|function| function.name().eq_ignore_ascii_case(name))
    }

    fn apply(self, value: f64) -> f64 {
        match self {
            Self::Sin => value.sin(),
            Self::Cos => value.cos(),
            Self::Tan => value.tan(),
            Self::Cot => 1.0 / value.tan(),
            Self::Sec => 1.0 / value.cos(),
            Self::Csc => 1.0 / value.sin(),
            Self::Sqrt => value.sqrt(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Expr {
    Number(f64),
    Symbol(Symbol),
    Pi,
    Negate(Box<Self>),
    Add(Box<Self>, Box<Self>),
    Subtract(Box<Self>, Box<Self>),
    Multiply(Box<Self>, Box<Self>),
    Divide(Box<Self>, Box<Self>),
    Power(Box<Self>, Box<Self>),
    Call(Function, Box<Self>),
}

impl Expr {
    fn evaluate(&self, triangle: &FormulaTriangle) -> Result<f64, EtcError> {
        let value = self.value(triangle)?;
        if value.is_finite() {
            Ok(value)
        } else {
            Err(EtcError::NonFinite)
        }
    }

    fn value(&self, triangle: &FormulaTriangle) -> Result<f64, EtcError> {
        match self {
            Self::Number(value) => Ok(*value),
            Self::Symbol(symbol) => Ok(symbol_value(*symbol, triangle)),
            Self::Pi => Ok(std::f64::consts::PI),
            Self::Negate(inner) => Ok(-inner.value(triangle)?),
            Self::Add(left, right) => Ok(left.value(triangle)? + right.value(triangle)?),
            Self::Subtract(left, right) => Ok(left.value(triangle)? - right.value(triangle)?),
            Self::Multiply(left, right) => Ok(left.value(triangle)? * right.value(triangle)?),
            Self::Divide(left, right) => {
                let denominator = right.value(triangle)?;
                if denominator == 0.0 {
                    return Err(EtcError::DivisionByZero);
                }
                Ok(left.value(triangle)? / denominator)
            }
            Self::Power(base, exponent) => {
                Ok(base.value(triangle)?.powf(exponent.value(triangle)?))
            }
            Self::Call(function, argument) => Ok(function.apply(argument.value(triangle)?)),
        }
    }
}

fn symbol_value(symbol: Symbol, triangle: &FormulaTriangle) -> f64 {
    match symbol {
        Symbol::SideA => triangle.a(),
        Symbol::SideB => triangle.b(),
        Symbol::SideC => triangle.c(),
        Symbol::AngleA => triangle.angle_a(),
        Symbol::AngleB => triangle.angle_b(),
        Symbol::AngleC => triangle.angle_c(),
        Symbol::Semiperimeter => triangle.semiperimeter(),
        Symbol::Circumradius => triangle.circumradius(),
        Symbol::Inradius => triangle.inradius(),
        Symbol::Area => triangle.area(),
        Symbol::ConwayA => triangle.conway_a(),
        Symbol::ConwayB => triangle.conway_b(),
        Symbol::ConwayC => triangle.conway_c(),
        Symbol::ConwayOmega => triangle.conway_omega(),
        Symbol::BrocardAngle => triangle.brocard_angle(),
    }
}

struct Parser {
    tokens: Vec<Token>,
    position: usize,
    depth: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.position)
    }

    fn advance(&mut self) -> Option<Token> {
        let token = self.tokens.get(self.position).cloned();
        if token.is_some() {
            self.position += 1;
        }
        token
    }

    fn expression(&mut self) -> Result<Expr, EtcError> {
        self.sum()
    }

    fn sum(&mut self) -> Result<Expr, EtcError> {
        let mut expression = self.product()?;
        loop {
            let operator = match self.peek() {
                Some(Token::Plus) => Some(true),
                Some(Token::Minus) => Some(false),
                _ => None,
            };
            let Some(add) = operator else {
                return Ok(expression);
            };
            self.advance();
            let right = self.product()?;
            expression = if add {
                Expr::Add(Box::new(expression), Box::new(right))
            } else {
                Expr::Subtract(Box::new(expression), Box::new(right))
            };
        }
    }

    fn product(&mut self) -> Result<Expr, EtcError> {
        let mut expression = self.implicit()?;
        loop {
            let operator = match self.peek() {
                Some(Token::Star) => Some(true),
                Some(Token::Slash) => Some(false),
                _ => None,
            };
            let Some(multiply) = operator else {
                return Ok(expression);
            };
            self.advance();
            let right = self.implicit()?;
            expression = if multiply {
                Expr::Multiply(Box::new(expression), Box::new(right))
            } else {
                Expr::Divide(Box::new(expression), Box::new(right))
            };
        }
    }

    /// Juxtaposition, such as `2R`, `bc`, or `a(b + c)`.
    ///
    /// Implicit multiplication binds tighter than `/`, so `1/2R` is
    /// `1/(2R)`, matching how ETC writes reciprocals of products.
    fn implicit(&mut self) -> Result<Expr, EtcError> {
        self.implicit_product(false)
    }

    /// Argument of a parenthesized-less function call, such as `sin 2A`.
    ///
    /// A following function word starts a new factor, so `sin A cos B` is
    /// `sin(A) * cos(B)` while `sin 2A` is `sin(2 * A)`.
    fn argument(&mut self) -> Result<Expr, EtcError> {
        self.implicit_product(true)
    }

    fn implicit_product(&mut self, stop_at_function: bool) -> Result<Expr, EtcError> {
        let mut expression = self.unary()?;
        while self.starts_operand() && !(stop_at_function && self.peek_is_function()) {
            let right = self.unary()?;
            expression = Expr::Multiply(Box::new(expression), Box::new(right));
        }
        Ok(expression)
    }

    fn starts_operand(&self) -> bool {
        matches!(
            self.peek(),
            Some(Token::Number(_) | Token::Word(_) | Token::OpenParen | Token::OpenBracket),
        )
    }

    fn peek_is_function(&self) -> bool {
        match self.peek() {
            Some(Token::Word(word)) => is_function_word(word),
            _ => false,
        }
    }

    fn unary(&mut self) -> Result<Expr, EtcError> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(EtcError::NestingTooDeep { limit: MAX_DEPTH });
        }
        let result = match self.peek() {
            Some(Token::Minus) => {
                self.advance();
                self.unary().map(Box::new).map(Expr::Negate)
            }
            Some(Token::Plus) => {
                self.advance();
                self.unary()
            }
            _ => self.power(),
        };
        self.depth -= 1;
        result
    }

    fn power(&mut self) -> Result<Expr, EtcError> {
        let base = self.atom()?;
        if matches!(self.peek(), Some(Token::Caret)) {
            self.advance();
            let exponent = self.unary()?;
            return Ok(Expr::Power(Box::new(base), Box::new(exponent)));
        }
        Ok(base)
    }

    fn atom(&mut self) -> Result<Expr, EtcError> {
        match self.advance() {
            Some(Token::Number(value)) => Ok(Expr::Number(value)),
            Some(Token::Word(word)) => self.word(&word),
            Some(Token::OpenParen) => self.group(&Token::CloseParen),
            Some(Token::OpenBracket) => self.group(&Token::CloseBracket),
            Some(token) => Err(EtcError::Expected {
                expected: "an operand",
                found: token.describe(),
            }),
            None => Err(EtcError::UnexpectedEnd),
        }
    }

    fn group(&mut self, closing: &Token) -> Result<Expr, EtcError> {
        let expression = self.expression()?;
        match self.advance() {
            Some(token) if token == *closing => Ok(expression),
            Some(token) => Err(EtcError::Expected {
                expected: "a closing delimiter",
                found: token.describe(),
            }),
            None => Err(EtcError::UnexpectedEnd),
        }
    }

    fn word(&mut self, word: &str) -> Result<Expr, EtcError> {
        if word.eq_ignore_ascii_case("pi") || word == "π" {
            return Ok(Expr::Pi);
        }
        if word.eq_ignore_ascii_case("omega") || word == "ω" {
            return Ok(Expr::Symbol(Symbol::BrocardAngle));
        }
        if let Some(function) = Function::from_name(word) {
            let argument = self.argument()?;
            return Ok(Expr::Call(function, Box::new(argument)));
        }
        for function in Function::ALL {
            let name = function.name();
            if let Some(prefix) = word.get(..name.len())
                && word.len() > name.len()
                && prefix.eq_ignore_ascii_case(name)
            {
                let argument = word_product(&word[name.len()..])?;
                return Ok(Expr::Call(function, Box::new(argument)));
            }
        }
        word_product(word)
    }
}

/// Whether a word starts a function call, either exactly or as `sinA`.
fn is_function_word(word: &str) -> bool {
    Function::from_name(word).is_some()
        || Function::ALL.into_iter().any(|function| {
            let name = function.name();
            word.len() > name.len()
                && word
                    .get(..name.len())
                    .is_some_and(|prefix| prefix.eq_ignore_ascii_case(name))
        })
}

/// Splits a run of letters into a product of known symbols.
fn word_product(word: &str) -> Result<Expr, EtcError> {
    let mut position = 0;
    let mut expression: Option<Expr> = None;
    while position < word.len() {
        let rest = &word[position..];
        let Some((name, symbol)) = SYMBOLS.iter().find(|(name, _)| rest.starts_with(name)) else {
            return Err(EtcError::UnknownSymbol {
                symbol: rest.to_owned(),
            });
        };
        let factor = Expr::Symbol(*symbol);
        expression = Some(match expression {
            Some(left) => Expr::Multiply(Box::new(left), Box::new(factor)),
            None => factor,
        });
        position += name.len();
    }
    expression.ok_or(EtcError::EmptyExpression)
}

/// Splits an ETC center expression into its top-level `:`-separated components.
///
/// Colons inside parentheses or square brackets stay part of their component.
#[must_use]
pub(crate) fn components(expression: &str) -> Vec<&str> {
    let mut components = Vec::new();
    let mut depth = 0usize;
    let mut start = 0;
    for (offset, character) in expression.char_indices() {
        match character {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            ':' if depth == 0 => {
                components.push(&expression[start..offset]);
                start = offset + character.len_utf8();
            }
            _ => {}
        }
    }
    components.push(&expression[start..]);
    components
}

#[cfg(test)]
mod tests {
    use super::{components, evaluate};
    use crate::EtcError;
    use crate::triangle::ReferenceTriangle;

    fn triangle() -> ReferenceTriangle {
        ReferenceTriangle::new(4.0, 5.0, 6.0).expect("triangle")
    }

    #[test]
    fn splits_only_top_level_components() {
        assert_eq!(components("a : b : c"), vec!["a ", " b ", " c"]);
        assert_eq!(components("a : (b : c) : d"), vec!["a ", " (b : c) ", " d"]);
        assert_eq!(components("a : [b : c] : d"), vec!["a ", " [b : c] ", " d"]);
        assert_eq!(components("a : b :"), vec!["a ", " b ", ""]);
    }

    #[test]
    fn implicit_multiplication_binds_operands() {
        let triangle = triangle();
        let two_r = evaluate("2R", &triangle).expect("2R");
        assert!((two_r - 2.0 * triangle.circumradius()).abs() < 1e-12);
        let sin_a = evaluate("sinA", &triangle).expect("sinA");
        assert!((sin_a - triangle.angle_a().sin()).abs() < 1e-12);
        let product = evaluate("bc", &triangle).expect("bc");
        assert!((product - triangle.b() * triangle.c()).abs() < 1e-12);
    }

    #[test]
    fn square_brackets_group_like_parentheses() {
        assert!((evaluate("Sqrt[9]", &triangle()).expect("sqrt") - 3.0).abs() < 1e-12);
    }

    #[test]
    fn unary_minus_binds_looser_than_power() {
        assert!((evaluate("-2^2", &triangle()).expect("power") + 4.0).abs() < 1e-12);
        assert!((evaluate("(-2)^2", &triangle()).expect("power") - 4.0).abs() < 1e-12);
    }

    #[test]
    fn reports_descriptive_errors() {
        let triangle = triangle();
        assert!(matches!(
            evaluate("a + q", &triangle),
            Err(EtcError::UnknownSymbol { .. })
        ));
        assert!(matches!(
            evaluate("a +", &triangle),
            Err(EtcError::UnexpectedEnd)
        ));
        assert!(matches!(
            evaluate("(a + b", &triangle),
            Err(EtcError::UnexpectedEnd)
        ));
        assert!(matches!(
            evaluate("a / 0", &triangle),
            Err(EtcError::DivisionByZero)
        ));
        assert!(matches!(
            evaluate("sqrt(-1)", &triangle),
            Err(EtcError::NonFinite)
        ));
        assert!(matches!(
            evaluate("1.2.3", &triangle),
            Err(EtcError::InvalidNumber { .. })
        ));
        assert!(matches!(
            evaluate("a @ b", &triangle),
            Err(EtcError::UnexpectedCharacter { .. })
        ));
        assert!(matches!(
            evaluate("   ", &triangle),
            Err(EtcError::EmptyExpression)
        ));
    }
}
