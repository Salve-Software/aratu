# Roteiro

Cada fase termina com um número medido contra o nativo. Fase que não ganha no benchmark que
ela mira volta para a prancheta antes de a próxima começar.

## Fase 0 — Fundação

- [x] Cena em colunas com slots estáveis e páginas sujas (`aratu-scene`)
- [x] Quads com SDF, um draw call por camada, buffers persistentes (`aratu-render`)
- [x] Shell com winit, desenho sob demanda, relatório de frames (`aratu-shell`)
- [x] Exemplo `rects`: 100 mil quads, arrastar, rolar, modo benchmark
- [x] Testes de pixel na GPU

## Fase 1 — Medir contra o nativo

- [ ] Protocolo e harness de benchmark (`docs/benchmarks/`, `bench/`)
- [ ] macOS: braços AppKit + CALayer e SwiftUI
- [ ] iOS: `rects` no simulador e em aparelho; braços UIKit e SwiftUI
- [ ] Android: `rects` no emulador e em aparelho; braços Views e Compose
- [ ] Custo fixo por frame: medir wgpu contra wgpu-hal e Metal direto

## Fase 2 — Texto

- [ ] Shaping e quebra de linha, com cache
- [ ] Atlas de glifos na GPU, um draw call por camada também para texto
- [ ] Fallback de fontes, emoji, direita para esquerda
- [ ] Benchmark: tela cheia de texto contra UILabel e TextView

## Fase 3 — Núcleo de UI

- [ ] Árvore de nós em colunas
- [ ] Layout incremental
- [ ] Signals finos, sem diff de árvore
- [ ] Macro `view!`, que resolve no build o que é estático
- [ ] Imagens, recorte e opacidade por camada

## Fase 4 — Listas e scroll

- [ ] Lista virtualizada
- [ ] Física de scroll de cada plataforma
- [ ] Scroll que conhece o futuro: preparar linhas com prazo, a partir da trajetória
- [ ] Benchmark: feed de 100 mil itens contra UICollectionView, RecyclerView e LazyColumn

## Fase 5 — Threads e animação

- [ ] Thread de render separada da thread de UI
- [ ] Kernel de animação avaliado na thread de render
- [ ] Layout e shaping em workers

## Fase 6 — Abertura a partir do frame pronto

- [ ] Snapshot da cena e do atlas, mapeado em memória na abertura
- [ ] Shaders e texto estático preparados no build
- [ ] Benchmark: cold start contra UIKit e Compose

## Fase 7 — UI dirigida pela GPU

- [ ] Culling e montagem de draw calls na GPU
- [ ] Caminho alternativo para drivers Vulkan ruins

## Fase 8 — Plataforma

- [ ] Shells próprios para iOS e Android, com controle do tempo de entrada
- [ ] Teclado e IME
- [ ] Acessibilidade: VoiceOver e TalkBack
- [ ] Views nativas embutidas (mapa, câmera, webview)
- [ ] Navegação e ciclo de vida

## Fase 9 — OTA de templates

- [ ] Template binário gerado pela mesma macro, assinado
- [ ] Ações registradas por nome, versão mínima do binário, rollback

## Fase 10 — Ferramentas

- [ ] CLI, hot reload, inspetor de tela, profiler
