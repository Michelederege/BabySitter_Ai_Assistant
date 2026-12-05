#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![allow(dead_code)]

#[macro_use]
mod logsetup;
mod citations;
mod commands;
mod controller;
mod deskstore;
mod filefind;
mod fmt;
mod gamebudget;
mod games;
mod goals;
mod gpu;
mod hotkeys;
mod intelligence;
mod journal;
mod netinfo;
mod ollama;
mod paths;
mod platform;
mod power;
mod privatefile;
mod procs;
mod pyre;
mod quiet;
mod screenwatch;
mod security;
mod sessions;
mod settings;
mod status;
mod tables;
mod timeutil;
mod voice;
mod winhotkey;
mod wishlist;

mod knowledge;
mod personality;
mod prompt;
mod speech;
mod techref;
mod writing;
mod assistant;
mod phrasing;
fn main() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("error while running BabySitter");
}
