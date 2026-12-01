//! Gnosis Engine: Núcleo headless de controladores e orquestração em 100% Safe Rust.
//!
//! Diretrizes de Qualidade:
//! - 100% Rust Seguro (`#![forbid(unsafe_code)]`).
//! - Zero pânicos em tempo de execução (`clippy::unwrap_used`, `clippy::expect_used`, `clippy::panic`).
//! - Zero dependência de toolkit gráfico (Slint/Qt/SDL): expõe estado e framebuffers RGBA8 puros.

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]

pub mod canvas_renderer;
pub mod canvas_view;
pub mod document_editor;
pub mod editor;
pub mod engine;
pub mod fuzzy;
pub mod graph_view;
pub mod grimoire;
pub mod quick_switcher;
pub mod runtime;
pub mod settings;
pub mod state;
pub mod sticker_picker;
pub mod sync_dialog;
pub mod tabs;
pub mod theme;
pub mod touch;

pub use canvas_view::{CanvasEdgeVisual, CanvasNodeVisual, CanvasViewController};
pub use document_editor::{DocumentEditor, DocumentKeyOutcome, DocumentThemeColors};
pub use editor::{EditorController, EditorMode, RenderBlockModel};
pub use engine::{
    EngineGrimoireDto, EngineQuickItemDto, EngineSettingsDto, EngineStickerDto,
    EngineSyncStatusDto, EngineTabDescriptor, EngineTabKind, EngineViewMode, EngineViewportInput,
    GnosisEngine,
};
pub use fuzzy::{fuzzy_match, FuzzyMatch};
pub use graph_view::{GraphEdgeVisual, GraphNodeVisual, GraphViewController, PhysicsStatus};
pub use grimoire::{GrimoireInfo, GrimoireManager};
pub use quick_switcher::{QuickItem, QuickItemType, QuickMode, QuickSwitcherManager};
pub use runtime::{
    load_confirm_before_delete, load_renderer_preference, save_confirm_before_delete,
    save_renderer_preference, RenderBackendMode, RuntimePreferences,
};
pub use settings::{SettingsController, SettingsTab, UserSettings};
pub use state::{AppState, FileTreeEntry, TreeItemModel};
pub use sticker_picker::{StickerItem, StickerPickerController};
pub use sync_dialog::{ConnectedPeerInfo, SyncDialogController};
pub use tabs::{EditorPane, NavigationHistory, SplitDirection, TabItem, TabManager};
pub use theme::{ThemeColors, ThemeManager};
pub use touch::{InertiaPhysics, PinchState, TouchAction, TouchGestureTracker, TouchPoint};
