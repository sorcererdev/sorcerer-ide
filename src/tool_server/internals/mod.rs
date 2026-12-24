//! The private part of the tool server feature: its domain, the ports its commands and
//! queries depend on, and the adapters that implement them. Only this feature can reach it.

pub mod adapters;
pub mod domain;
pub mod ports;
