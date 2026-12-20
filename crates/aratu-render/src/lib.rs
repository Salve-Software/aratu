//! O contrato entre o shell e um backend de GPU, e os testes de pixel que todo backend passa.

#[cfg(feature = "conformance")]
pub mod conformance;

use aratu_scene::{Rgba, Scene};

/// Área de desenho em pixels físicos; `scale` é quantos deles formam um pixel lógico.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub width: u32,
    pub height: u32,
    pub scale: f32,
}

/// O que um `sync` mandou para a GPU.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SyncStats {
    pub bytes: u64,
    pub writes: u32,
}

impl SyncStats {
    pub fn add(&mut self, bytes: u64) {
        self.bytes += bytes;
        self.writes += 1;
    }
}

/// Resultado de pedir o próximo frame: desenhar, pedir de novo ou esperar o próximo evento.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameStart {
    Ready,
    Retry,
    Skip,
}

/// Um backend desenhando numa janela; o shell chama os passos de um frame nesta ordem.
pub trait WindowRenderer {
    fn resize(&mut self, width: u32, height: u32);

    fn size(&self) -> (u32, u32);

    /// Espera o próximo drawable; com vsync, é aqui que um frame adiantado dorme.
    fn begin(&mut self) -> FrameStart;

    /// Envia à GPU só o que mudou na cena e a deixa limpa.
    fn sync(&mut self, scene: &mut Scene, scale: f32) -> SyncStats;

    /// Desenha no drawable de `begin` e devolve o número de draw calls.
    fn render(&mut self, clear: Rgba) -> u32;

    fn present(&mut self);
}
