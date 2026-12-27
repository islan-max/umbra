//! Functions that only have to be chosen.
use crate::hands::Press::{self, Key, Media};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Does {
    /// Down with the button and up with it. The second says if it repeats while it is held.
    Hold(Press, bool),
    Double(Press),
    /// All at once: Ctrl, Shift, Alt and Win, one bit each, and a key.
    Tap(u8, u8),
    /// Positive goes up. Repeats while it is held.
    Wheel(i32),
    /// Windows does not take Win + L from a program.
    Lock,
}
use Does::{Double, Hold, Lock, Tap, Wheel};

const CTRL: u8 = 1;
const SHIFT: u8 = 2;
const ALT: u8 = 4;
const WIN: u8 = 8;

pub type Ready = (&'static str, &'static str, Does);

pub const MOUSE: &[Ready] = &[
    ("left", "Clique esquerdo", Hold(Key(0xF1), false)),
    ("right", "Clique direito", Hold(Key(0xF2), false)),
    ("middle", "Clique do meio", Hold(Key(0xF3), false)),
    ("double", "Clique duplo", Double(Key(0xF1))),
    ("back", "Voltar", Hold(Key(0xF4), false)),
    ("forward", "Avançar", Hold(Key(0xF5), false)),
    ("scroll_up", "Rolar para cima", Wheel(120)),
    ("scroll_down", "Rolar para baixo", Wheel(-120)),
];
pub const MEDIA: &[Ready] = &[
    ("play_pause", "Tocar ou pausar", Hold(Media(0xB3), false)),
    ("next_track", "Próxima faixa", Hold(Media(0xB0), false)),
    ("prev_track", "Faixa anterior", Hold(Media(0xB1), false)),
    ("volume_up", "Volume mais", Hold(Media(0xAF), true)),
    ("volume_down", "Volume menos", Hold(Media(0xAE), true)),
    ("mute", "Sem som", Hold(Media(0xAD), false)),
];
pub const WINDOWS: &[Ready] = &[
    ("screenshot", "Print da tela", Tap(WIN, 0x46)),
    ("snip", "Recortar a tela", Tap(WIN | SHIFT, 0x16)),
    ("record", "Gravar a tela", Tap(WIN | ALT, 0x15)),
    ("game_bar", "Barra de jogos", Tap(WIN, 0x0A)),
    ("fullscreen", "Tela cheia", Tap(0, 0x44)),
    ("desktop", "Área de trabalho", Tap(WIN, 0x07)),
    ("alt_tab", "Trocar de janela", Tap(ALT, 0x2B)),
    ("tasks", "Janelas abertas", Tap(WIN, 0x2B)),
    ("close_window", "Fechar a janela", Tap(ALT, 0x3D)),
    ("start", "Menu Iniciar", Tap(WIN, 0)),
    ("search", "Pesquisar", Tap(WIN, 0x16)),
    ("explorer", "Explorador de Arquivos", Tap(WIN, 0x08)),
    ("settings", "Configurações", Tap(WIN, 0x0C)),
    ("keyboard", "Teclado na tela", Tap(WIN | CTRL, 0x12)),
    ("copy", "Copiar", Tap(CTRL, 0x06)),
    ("paste", "Colar", Tap(CTRL, 0x19)),
    ("undo", "Desfazer", Tap(CTRL, 0x1D)),
    ("lock", "Bloquear o PC", Lock),
];

pub fn find(id: &str) -> Option<&'static Ready> {
    [MOUSE, MEDIA, WINDOWS].into_iter().flatten().find(|(known, ..)| *known == id)
}
