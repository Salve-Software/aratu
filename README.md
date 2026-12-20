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
veredito: um Mac, na bateria, sem celular ainda. Método, dados brutos e onde perdemos em
[`docs/benchmarks/`](docs/benchmarks).

| Tela de elementos (`tiles`): 180 ladrilhos, 8 e um texto mudando por frame | Aratu  | AppKit |
| -------------------------------------------------------------------------- | -----: | -----: |
| Abertura até o primeiro frame                                              | 105 ms | 134 ms |
| Trabalho na thread principal por frame, p50                                | 245 µs | 400 µs |
| O mesmo com 1.800 ladrilhos                                                | 336 µs | 735 µs |
| CPU do processo                                                            | 0,54 s | 0,38 s |
| Pico de memória                                                            | 90 MB  | 17 MB  |

| Quads soltos (`rects`): 100 mil na cena, 1.000 se movendo por frame | Aratu  | AppKit  |
| -------------------------------------------------------------------- | -----: | ------: |
| Abertura até o primeiro frame                                        | 117 ms | 673 ms  |
| Trabalho na thread principal por frame, p50                          | 143 µs | 7,2 ms  |
| CPU do processo                                                      | 0,54 s | 5,02 s  |
| Frames atrasados                                                     | 2      | 56      |

Onde o Aratu ainda perde: em tela pequena, na CPU do processo e na memória. As duas vêm de
desenhar a própria janela com Metal. Apresentar um frame por `CAMetalLayer` custa cerca de
700 µs de CPU sem desenhar nada, e o Aratu inteiro soma 750 µs; num app de `CALayer` quem
desenha é o WindowServer. A proposta para sair desse piso está no
[ADR-0009](docs/adrs/adr-0009-apresentar-pelas-camadas-do-compositor.md).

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
