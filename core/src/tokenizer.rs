pub(crate) mod read_city;
pub(crate) mod read_city_with_county_name_completion;
pub(crate) mod read_prefecture;
pub(crate) mod read_town;

use crate::domain::common::token::{Token, append_token};
use std::marker::PhantomData;

#[derive(Debug)]
pub(crate) struct Init;
#[derive(Debug)]
pub(crate) struct PrefectureNameFound;
#[derive(Debug)]
pub(crate) struct CityNameFound;
#[derive(Debug)]
pub(crate) struct CityNameNotFound;
#[derive(Debug)]
pub(crate) struct TownNameFound;
#[derive(Debug)]
pub(crate) struct End;

#[derive(Debug)]
pub struct Tokenizer<State> {
    pub(crate) tokens: Vec<Token>,
    rest: String,
    _state: PhantomData<State>,
}

impl<T> Tokenizer<T> {
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn remainder(&self) -> &str {
        &self.rest
    }

    fn get_prefecture_name(&self) -> Option<&str> {
        for token in &self.tokens {
            if let Token::Prefecture(prefecture_name) = token {
                return Some(prefecture_name);
            };
        }
        None
    }

    pub(crate) fn finish(&self) -> Tokenizer<End> {
        Tokenizer {
            tokens: append_token(&self.tokens, Token::Rest(self.rest.clone())),
            rest: "".to_string(),
            _state: PhantomData::<End>,
        }
    }
}
