//! ZDM Server: one place for files, and who may see what. It runs on Linux only.
#![cfg(target_os = "linux")]
pub mod downloads;
pub mod house;
pub mod jellyfin;
pub mod people;
pub mod sftp;
pub mod share;
pub mod transmission;
pub mod web;
