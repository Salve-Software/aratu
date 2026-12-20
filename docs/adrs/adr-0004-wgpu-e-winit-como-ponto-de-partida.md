# ADR-0004: wgpu e winit como Ponto de Partida

**Status:** Aprovado
**Data:** 2026-12-19
**Versão:** 1.0

---

## Contexto

**Problema Identificado:**
Para medir contra o nativo, o Aratu precisa primeiro desenhar em macOS, iOS e Android. Escrever
Metal, Vulkan e três shells de plataforma à mão atrasaria o primeiro número em semanas.

**Requisitos:**

- Primeiro pixel em macOS, iOS e Android com uma base de código
- Poder trocar a camada de GPU e a de plataforma depois, sem reescrever o resto

---

## Decisão

- **wgpu 31** para a GPU (Metal no iOS e no macOS, Vulkan no Android), preso ao crate
  `aratu-render`.
- **winit 0.30** para janela, entrada e laço de eventos, preso ao crate `aratu-shell`.

Os dois são ponto de partida. Cada um sai quando um benchmark mostrar que ele é o gargalo.

Medido em 2026-12-19 (MacBook M4, `--release`, `rects --auto --frames 600`, 100 mil quads,
2 draw calls, 48 bytes enviados por frame):

| Etapa do frame | Média   |
| -------------- | ------- |
| update (app)   | 16 µs   |
| upload         | 97 µs   |
| encode + submit| 240 µs  |
| present        | 28 µs   |

O frame faz quase nada e ainda custa cerca de 400 µs de CPU. Esse piso é do wgpu: validação,
buffer de staging por escrita e tradução de comandos.

---

## Alternativas Consideradas

- **Metal e Vulkan direto desde o começo.** É onde o piso some, e é o destino provável do
  caminho quente. Rejeitada agora porque dobra o trabalho antes de existir um benchmark para
  dizer se vale.
- **wgpu-hal.** A camada de baixo do wgpu, sem validação. API instável entre versões e
  `unsafe` em toda chamada. Candidata à primeira troca.
- **Shells próprios com `objc2` e `android-activity`.** Necessários para ler o toque no último
  instante e para teclado e acessibilidade. Ficam para a fase 8, e antes disso se a latência
  de toque for medida como perda.

---

## Consequências

**Positivas:**

- Do zero a 100 mil quads a 120 Hz, com testes de pixel, numa noite
- A mesma base roda em macOS, iOS e Android

**Negativas:**

- **Piso de CPU por frame maior que o necessário.** Sem mitigação até a troca; o relatório do
  shell mostra a etapa para a troca ser medida.
- **Sem controle do instante em que a entrada é lida.** O winit entrega os eventos entre
  frames.
- **`get_current_texture` bloqueia a thread principal** esperando o vsync.
- **O binário carrega backends e validação que o app não usa.** Tamanho a medir.

---

## Referências

- `crates/aratu-render/src/gpu.rs`, `crates/aratu-shell/src/lib.rs`
- `docs/benchmarks/2026-12-19-macos-rects.md`
