//! The arithmetic of the game's equation strings, such as
//! `(2.1*(itemLevel*6.55)^1.25-1.80)*0.8+7`.

use std::collections::HashMap;

use crate::{Error, Result};

/// Evaluates an equation with the given variables. Unknown variables are 0.
pub fn evaluate(equation: &str, variables: &HashMap<&str, f64>) -> Result<f64> {
    let mut parser = Parser {
        chars: equation.as_bytes(),
        pos: 0,
        equation,
        variables,
    };
    let value = parser.sum()?;
    parser.skip_spaces();
    if parser.pos != parser.chars.len() {
        return Err(parser.error("unexpected text"));
    }
    Ok(value)
}

struct Parser<'a> {
    chars: &'a [u8],
    pos: usize,
    equation: &'a str,
    variables: &'a HashMap<&'a str, f64>,
}

impl Parser<'_> {
    fn error(&self, what: &str) -> Error {
        Error::format(
            "equation",
            format!("{what} at position {} of {}", self.pos, self.equation),
        )
    }

    fn skip_spaces(&mut self) {
        while self.chars.get(self.pos).is_some_and(|c| c.is_ascii_whitespace()) {
            self.pos = self.pos.saturating_add(1);
        }
    }

    fn eat(&mut self, wanted: u8) -> bool {
        self.skip_spaces();
        if self.chars.get(self.pos) == Some(&wanted) {
            self.pos = self.pos.saturating_add(1);
            true
        } else {
            false
        }
    }

    fn sum(&mut self) -> Result<f64> {
        let mut value = self.product()?;
        loop {
            if self.eat(b'+') {
                value += self.product()?;
            } else if self.eat(b'-') {
                value -= self.product()?;
            } else {
                return Ok(value);
            }
        }
    }

    fn product(&mut self) -> Result<f64> {
        let mut value = self.signed()?;
        loop {
            if self.eat(b'*') {
                value *= self.signed()?;
            } else if self.eat(b'/') {
                value /= self.signed()?;
            } else {
                return Ok(value);
            }
        }
    }

    fn signed(&mut self) -> Result<f64> {
        if self.eat(b'-') {
            return Ok(-self.signed()?);
        }
        if self.eat(b'+') {
            return self.signed();
        }
        self.power()
    }

    fn power(&mut self) -> Result<f64> {
        let base = self.atom()?;
        if self.eat(b'^') {
            return Ok(base.powf(self.signed()?));
        }
        Ok(base)
    }

    fn atom(&mut self) -> Result<f64> {
        self.skip_spaces();
        if self.eat(b'(') {
            let value = self.sum()?;
            if !self.eat(b')') {
                return Err(self.error("missing )"));
            }
            return Ok(value);
        }
        let start = self.pos;
        let first = self
            .chars
            .get(start)
            .copied()
            .ok_or_else(|| self.error("unexpected end"))?;
        if first.is_ascii_digit() || first == b'.' {
            while self
                .chars
                .get(self.pos)
                .is_some_and(|c| c.is_ascii_digit() || *c == b'.')
            {
                self.pos = self.pos.saturating_add(1);
            }
            return self
                .equation
                .get(start..self.pos)
                .unwrap_or_default()
                .parse()
                .map_err(|_| self.error("bad number"));
        }
        if first.is_ascii_alphabetic() || first == b'_' {
            while self
                .chars
                .get(self.pos)
                .is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_')
            {
                self.pos = self.pos.saturating_add(1);
            }
            return Ok(self
                .variables
                .get(self.equation.get(start..self.pos).unwrap_or_default())
                .copied()
                .unwrap_or(0.0));
        }
        Err(self.error("unexpected character"))
    }
}
