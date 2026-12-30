//! Fidele's windows, looked at and clicked by GPUI Kit's driver: `cargo windows [name]`. They never come on the screen.

#![cfg(unix)]

#[cfg(test)]
mod agents;
#[cfg(test)]
mod app;
#[cfg(test)]
mod branches;
#[cfg(test)]
mod code;
#[cfg(test)]
mod comments;
#[cfg(test)]
mod commits;
#[cfg(test)]
mod design;
#[cfg(test)]
mod diffs;
#[cfg(test)]
mod docs;
mod driver;
mod fidele;
#[cfg(test)]
mod joined;
mod lines;
#[cfg(test)]
mod reading;
mod repository;
#[cfg(test)]
mod show;
mod sidebar;
#[cfg(test)]
mod tabs;
#[cfg(test)]
mod title;
#[cfg(test)]
mod tuner;
#[cfg(test)]
mod windows;
