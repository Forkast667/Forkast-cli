//! A small contract that produces traffic worth replaying: persistent and
//! instance writes, events, a CPU-bound call and a call that can fail on chain.
#![no_std]

use soroban_sdk::{contract, contracterror, contractevent, contractimpl, contracttype, Env};

#[contracttype]
enum Key {
    Count,
    Closed,
    Claims,
}

#[contracterror]
#[derive(Copy, Clone)]
pub enum Error {
    Closed = 1,
}

#[contractevent]
pub struct Counted {
    pub count: u32,
}

#[contract]
pub struct Counter;

#[contractimpl]
impl Counter {
    /// Adds one to a persistent counter and publishes it.
    pub fn increment(env: Env) -> u32 {
        let count: u32 = env.storage().persistent().get(&Key::Count).unwrap_or(0) + 1;
        env.storage().persistent().set(&Key::Count, &count);
        Counted { count }.publish(&env);
        count
    }

    /// Burns CPU in guest code, so cost model changes are visible.
    pub fn work(_env: Env, rounds: u32) -> u64 {
        let mut value: u64 = 0xcbf2_9ce4_8422_2325;
        for round in 0..rounds {
            value = (value ^ u64::from(round)).wrapping_mul(0x0000_0100_0000_01b3);
        }
        value
    }

    /// Makes every later `claim` fail.
    pub fn close(env: Env) {
        env.storage().instance().set(&Key::Closed, &true);
    }

    /// Succeeds until the contract is closed.
    pub fn claim(env: Env) -> Result<u32, Error> {
        if env.storage().instance().has(&Key::Closed) {
            return Err(Error::Closed);
        }
        let claims: u32 = env.storage().persistent().get(&Key::Claims).unwrap_or(0) + 1;
        env.storage().persistent().set(&Key::Claims, &claims);
        Ok(claims)
    }
}
