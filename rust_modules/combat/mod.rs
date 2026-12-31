//! Engine adapters of the first combat slice: actors, casts, strikes, damage,
//! player input and the session that loads sectors. GAS owns every attribute,
//! tag, cost and cooldown; the tables of the documents own every number.

pub mod abilities;
pub mod actor;
pub mod asc;
pub mod damage;
pub mod data;
pub mod death;
pub mod hooks;
pub mod player;
pub mod ranks;
pub mod session;
pub mod strikes;
pub mod world;
