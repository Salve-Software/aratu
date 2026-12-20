# Aratu

Framework de UI mobile em Rust, do motor ao app, feito para ganhar do nativo em benchmark.

O aratu é um caranguejo dos manguezais brasileiros, conhecido pela agilidade. O mascote do
Rust também é um caranguejo.

<img src="docs/assets/tiles.png" width="300" alt="Tela do exemplo tiles: título, contador e uma grade de ladrilhos">

## Estado

Protótipo inicial. Já monta telas com layout, texto e toque, e já foi medido contra o AppKit no
Mac. Ainda não roda no iOS 27, não foi medido em celular, e falta
quase tudo o que um app de verdade precisa: listas, imagens, teclado, acessibilidade. O
andamento está em [`docs/ROADMAP.md`](docs/ROADMAP.md).

O que funciona hoje:

- cena retida em colunas, que sabe o que mudou desde o último frame
- retângulos com canto arredondado e borda, desenhados na GPU por SDF
- um draw call por camada, a partir de buffers que persistem entre frames
- backend Metal direto no macOS e no iOS, e wgpu nas outras plataformas
- no macOS, apresentação por `IOSurface` no compasso do display link, sem `CAMetalLayer`
- signals finos, layout flexbox e elementos com propriedades reativas
- texto: shaping, quebra de linha e glifos desenhados a partir de um atlas na GPU
- desenho sob demanda: com a tela parada, o processo dorme

## Rodando

Precisa de Rust estável (1.95 ou mais novo).

```sh
cargo run -p tiles --release                              # toque num ladrilho
cargo run -p rects --release                              # arraste um quad; role para mover tudo
cargo run -p rects --release -- --auto --frames 600       # benchmark: imprime o relatório
cargo run -p rects -- --screenshot quads.png              # um frame, sem abrir janela
cargo test --workspace
python3 bench/run.py                                      # compara com AppKit
```

## Um componente

```rust
fn tile(on: Signal<bool>) -> Element {
    row()
        .size(44.0, 44.0)
        .radius(10.0)
        .background(move || if on.get() { LIT } else { DIM })
        .on_tap(move || on.update(|lit| *lit = !*lit))
}

fn counter(lit: Memo<usize>, total: usize) -> Element {
    text(move || format!("{} de {total} acesos", lit.get())).font_size(14.0)
}
```

Cada função roda uma vez, ao montar a tela. Quando um signal muda, roda só a closure que o
leu: a cor daquele ladrilho, o texto daquele contador. O resto da tela não é tocado.

## Contra o nativo

Medido num MacBook M4 contra apps AppKit de `CALayer`, 600 frames a 120 Hz. É sinal, não
veredito: um Mac, sem celular ainda. Método, dados brutos e onde perdemos em
[`docs/benchmarks/`](docs/benchmarks).

| Tela de elementos (`tiles`), 8 ladrilhos e um texto mudando por frame | Aratu  | AppKit |
| ---------------------------------------------------------------------- | -----: | -----: |
| 180 ladrilhos: abertura até o primeiro frame                           | 104 ms | 119 ms |
| 180 ladrilhos: trabalho na thread principal por frame, p50             | 227 µs | 345 µs |
| 180 ladrilhos: CPU do processo                                         | 0,54 s | 0,36 s |
| 1.800 ladrilhos: trabalho na thread principal por frame, p50           | 280 µs | 726 µs |
| 1.800 ladrilhos: CPU do processo                                       | 0,55 s | 0,59 s |
| Pico de memória                                                        | 96 MB  | 17 MB  |

| Quads soltos (`rects`): 100 mil na cena, 1.000 se movendo por frame | Aratu  | AppKit  |
| -------------------------------------------------------------------- | -----: | ------: |
| Abertura até o primeiro frame                                        | 106 ms | 700 ms  |
| Trabalho na thread principal por frame, p50                          | 147 µs | 7,2 ms  |
| CPU do processo                                                      | 0,50 s | 4,97 s  |
| Frames atrasados                                                     | 1      | 46      |

Onde o Aratu ainda perde: em memória, e em CPU do processo nas telas pequenas em que quase
nada muda. As duas vêm de desenhar a própria janela na GPU: cada frame envia um render pass,
coisa que um app de `CALayer` deixa para o WindowServer. O
[ADR-0009](docs/adrs/adr-0009-apresentar-pelas-camadas-do-compositor.md) registra o que já foi
feito contra isso e o que falta tentar.

## Por dentro

| Crate            | Papel                                                      |
| ---------------- | ---------------------------------------------------------- |
| `aratu-scene`    | o que está na tela, em colunas, e o que mudou              |
| `aratu-reactive` | signals, memos e effects                                   |
| `aratu-ui`       | elementos, layout e propriedades reativas                  |
| `aratu-text`     | shaping e rasterização de glifos no atlas da cena          |
| `aratu-render`   | o contrato de um backend de GPU e os testes de pixel       |
| `aratu-metal`    | backend Metal: buffers compartilhados escritos no lugar    |
| `aratu-wgpu`     | backend wgpu, para as demais plataformas                   |
| `aratu-shell`    | janela, entrada e a decisão de quando desenhar             |

As decisões estão em [`docs/adrs/`](docs/adrs), e as convenções do código em
[`docs/contributing/`](docs/contributing). Quem vem de TypeScript começa por
[`docs/guia-rust.md`](docs/guia-rust.md).
