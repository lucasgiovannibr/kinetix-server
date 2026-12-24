// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Counts the connections of each address, so that a single one cannot take
//! every place.

use std::{
    collections::{HashMap, hash_map::Entry},
    net::{IpAddr, Ipv6Addr},
    sync::{Arc, Mutex, PoisonError},
};

#[derive(Debug)]
pub struct Guests {
    most: usize,
    /// Only the network accepts and drops connections, never the game.
    here: Mutex<HashMap<IpAddr, usize>>,
}

/// The place of a connection, free again when dropped.
#[derive(Debug)]
pub struct Place {
    guests: Arc<Guests>,
    address: IpAddr,
}

impl Guests {
    pub fn new(most: usize) -> Arc<Self> {
        Arc::new(Self {
            most,
            here: Mutex::default(),
        })
    }

    /// Nothing if the address has too many already.
    pub fn welcome(self: &Arc<Self>, address: IpAddr) -> Option<Place> {
        let address = house_of(address);
        let mut here = self.here.lock().unwrap_or_else(PoisonError::into_inner);
        let count = here.entry(address).or_default();
        if *count >= self.most {
            return None;
        }
        *count += 1;
        drop(here);
        Some(Place {
            guests: Arc::clone(self),
            address,
        })
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let here = self.guests.here.lock();
        let mut here = here.unwrap_or_else(PoisonError::into_inner);
        if let Entry::Occupied(mut count) = here.entry(self.address) {
            *count.get_mut() -= 1;
            if *count.get() == 0 {
                count.remove();
            }
        }
    }
}

/// One home has a whole range of addresses of the sixth version.
fn house_of(address: IpAddr) -> IpAddr {
    match address.to_canonical() {
        IpAddr::V6(address) => {
            let [a, b, c, d, ..] = address.segments();
            Ipv6Addr::new(a, b, c, d, 0, 0, 0, 0).into()
        }
        address @ IpAddr::V4(_) => address,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn an_address_takes_only_its_places() {
        let guests = Guests::new(2);
        let home: IpAddr = "10.0.0.1".parse().unwrap();
        let first = guests.welcome(home).unwrap();
        let second = guests.welcome(home).unwrap();
        assert!(guests.welcome(home).is_none());
        assert!(guests.welcome("::ffff:10.0.0.1".parse().unwrap()).is_none());
        assert!(guests.welcome("10.0.0.2".parse().unwrap()).is_some());
        drop(first);
        let third = guests.welcome(home).unwrap();
        drop((second, third));
        assert!(guests.here.lock().unwrap().is_empty());

        let one = guests.welcome("2001:db8::1".parse().unwrap()).unwrap();
        let two = guests.welcome("2001:db8::2".parse().unwrap()).unwrap();
        assert!(guests.welcome("2001:db8::3".parse().unwrap()).is_none());
        drop((one, two));
    }
}
