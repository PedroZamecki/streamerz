//! Application adapters shared by the frontend and automation clients.

pub mod accounts;
pub mod actions;
pub mod addons;
pub mod ai_assistant;
pub mod ai_context;
pub mod ai_runtime;
pub mod ai_service;
pub mod chat;
pub mod clipboard;
pub mod cloud;
pub mod command_palette;
pub mod connections;
pub mod doctor;
pub mod face;
pub mod face_page;
pub mod floating;
pub mod fonts;
pub mod frontend;
pub mod images;
pub mod integrations;
mod links;
pub mod log;
pub mod login;
pub mod look;
pub mod mcp_tools;
pub mod moderation;
pub mod moderation_activity;
pub mod moderation_chat;
pub mod moderation_kick;
pub mod moderation_rules;
pub mod moderation_settings;
pub mod moderation_suspicious;
pub mod moderation_tiktok;
pub mod modules;
pub mod navigation;
pub mod obs_layout;
pub mod obs_masks;
pub mod obs_setup;
pub mod obs_studio;
pub mod outputs;
pub mod overlay_alerts;
pub mod overlay_art;
pub mod overlay_generator;
pub mod overlay_history;
pub mod overlay_media;
pub mod overlay_templates;
pub mod overlay_test;
pub mod overlays;
pub mod pages;
pub mod parent;
pub mod polls;
pub mod preflight;
pub mod prompts;
pub mod protocol;
pub mod quick;
pub mod read;
pub mod recover;
#[cfg(windows)]
pub(crate) mod renderer_job;
pub mod requests;
pub mod requirements;
pub mod rewards;
pub mod sections;
pub mod setting_fields;
pub mod settings;
pub mod setup;
pub mod sounds;
pub mod status;
pub mod stream;
pub(crate) mod stream_studio;
pub mod table;
pub mod templates;
pub mod timers;
mod twitch_settings;
pub mod undo;
pub mod view;
pub mod voices;
pub mod wait;

/// Submit an engine operation to its existing single-thread runtime.
pub fn submit(
    commands: &tokio::sync::mpsc::UnboundedSender<crate::engine::UiCmd>,
    operation: impl FnOnce(&std::rc::Rc<crate::engine::Engine>) + Send + 'static,
) {
    let _ = commands.send(Box::new(operation));
}

#[cfg(test)]
mod boundary;
