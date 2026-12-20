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

- [x] Protocolo e harness de benchmark (`docs/benchmarks/`, `bench/run.py`)
- [x] macOS: braço AppKit + CALayer
- [x] macOS: tela de elementos com texto (`tiles`) contra CALayer e CATextLayer
- [ ] macOS: braço SwiftUI
- [ ] iOS: `rects` no simulador e em aparelho; braços UIKit e SwiftUI
- [ ] Android: `rects` no emulador e em aparelho; braços Views e Compose
- [x] Custo fixo por frame: backend Metal direto no lugar do wgpu (ADR-0005)
- [x] Medir o piso de apresentar um frame no macOS (`bench/floor.py`)
- [x] Apresentar por `IOSurface` no lugar do `CAMetalLayer` (ADR-0009, passo 1)
- [x] Compasso dos frames por display link
- [ ] Rasterizar na CPU o dano pequeno, sem enviar à GPU (ADR-0009, passo 4)
- [ ] Rolagem pelo compositor do sistema, para cena que só se desloca (ADR-0009, passo 2)

## Fase 2 — Texto

- [x] Shaping e quebra de linha (`aratu-text`, sobre o cosmic-text)
- [x] Atlas de glifos na cena, enviado à GPU só na região que mudou
- [x] Glifos como instâncias, um draw call por camada (backend Metal)
- [x] Elemento `text`, com conteúdo fixo ou reativo (`aratu-ui`)
- [x] Glifos no backend wgpu, com os mesmos testes de conformidade
- [x] Guardar o texto já formado por rótulo, em vez de formar duas vezes por mudança
- [x] Ler só a fonte de interface na abertura; as outras, quando um texto pede
- [ ] Buscar no CoreText só a fonte que cobre o glifo que faltou
- [ ] Atlas que cresce ou descarta quando enche; emoji e glifos coloridos
- [ ] Fallback de fontes, direita para esquerda
- [ ] Benchmark: tela cheia de texto contra UILabel e TextView

## Fase 3 — Núcleo de UI

- [x] Signals finos, sem diff de árvore (`aratu-reactive`)
- [x] Elementos em colunas, com layout flexbox (`aratu-ui`, sobre o taffy)
- [x] Propriedade reativa: cor de fundo ligada a signal
- [x] Propriedades reativas de layout: largura, altura, `grow`, `padding` e `gap`
- [x] Visibilidade reativa (`hidden`): o elemento sai do layout e os glifos dele são removidos
- [ ] Filhos dinâmicos: inserir e remover elementos depois de montar
- [ ] Z-order que não dependa da ordem de montagem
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

- [ ] Shell de iOS próprio, com `UIScene`: o winit 0.30 não abre no iOS 27
- [ ] Shell de Android próprio, com controle do tempo de entrada
- [ ] Teclado e IME
- [ ] Acessibilidade: VoiceOver e TalkBack
- [ ] Views nativas embutidas (mapa, câmera, webview)
- [ ] Navegação e ciclo de vida

## Fase 9 — OTA de templates

- [ ] Template binário gerado pela mesma macro, assinado
- [ ] Ações registradas por nome, versão mínima do binário, rollback

## Fase 10 — Ferramentas

- [ ] CLI, hot reload, inspetor de tela, profiler
