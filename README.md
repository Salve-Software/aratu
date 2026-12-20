# Aratu

Framework de UI mobile em Rust, do motor ao app, feito para ganhar do nativo em benchmark.

O aratu é um caranguejo dos manguezais brasileiros, conhecido pela agilidade. O mascote do
Rust também é um caranguejo.

![100 mil quads desenhados em dois draw calls](docs/assets/rects.png)

## Estado

Protótipo inicial. Desenha, mas ainda não tem texto, layout nem componentes, e ainda não foi
comparado com o nativo. O andamento está em [`docs/ROADMAP.md`](docs/ROADMAP.md).

O que funciona hoje:

- cena retida em colunas, que sabe o que mudou desde o último frame
- retângulos com canto arredondado e borda, desenhados na GPU por SDF
- um draw call por camada, a partir de buffers que persistem entre frames
- desenho sob demanda: com a tela parada, o processo dorme

## Rodando

Precisa de Rust estável (1.95 ou mais novo).

```sh
cargo run -p rects --release                              # arraste um quad; role para mover tudo
cargo run -p rects --release -- --auto --frames 600       # benchmark: imprime o relatório
cargo run -p rects -- --screenshot quads.png              # um frame, sem abrir janela
cargo test --workspace
```

## Primeiro número

MacBook M4, tela de 120 Hz, build `--release`, 100 mil quads animados por 600 frames:

| Medida                           | Valor            |
| -------------------------------- | ---------------- |
| Frames por segundo               | 118,5            |
| Intervalo entre frames, p99      | 8,97 ms          |
| Trabalho de CPU por frame, p50   | 403 µs           |
| Trabalho de CPU por frame, p99   | 666 µs           |
| Bytes enviados à GPU por frame   | 48               |
| Draw calls                       | 2                |

É só o Aratu contra ele mesmo. A comparação com AppKit, UIKit e Compose é o próximo passo.

## Por dentro

| Crate          | Papel                                                        |
| -------------- | ------------------------------------------------------------ |
| `aratu-scene`  | o que está na tela, em colunas, e o que mudou                |
| `aratu-render` | GPU: buffers persistentes, um draw call por camada           |
| `aratu-shell`  | janela, entrada e a decisão de quando desenhar               |

As decisões estão em [`docs/adrs/`](docs/adrs), e as convenções do código em
[`docs/contributing/`](docs/contributing). Quem vem de TypeScript começa por
[`docs/guia-rust.md`](docs/guia-rust.md).
