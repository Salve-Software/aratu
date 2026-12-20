# Aratu contra AppKit no macOS: cenário `rects`, terceira rodada

**Data:** 2026-12-20. **Dados brutos:** `bench/results/2026-12-20-0003-rects/`.

Mesmo cenário e mesmos braços de `2026-12-19-macos-rects-metal.md`, medidos de novo porque o
harness mudou em dois pontos:

- **Aquecimento.** Cada braço roda uma vez antes de medir. A primeira execução de um binário
  recém-compilado chegava a 583 ms até o primeiro frame, e caía no braço que rodasse primeiro;
  era de lá que vinham os 264 ms do Aratu com 1.000 quads na rodada anterior.
- **Observador do AppKit.** O trabalho na thread principal do `appkit-layers` agora é medido
  depois do commit do Core Animation, e não possivelmente antes dele.

O código do Aratu que este cenário exercita não mudou. Continua sendo sinal, não veredito: um
Mac, na bateria, duas repetições.

## Condições

- **date:** 2026-12-20 00:03 -0300
- **machine:** Apple M4
- **model:** Mac16,1
- **os:** macOS 26.6.2
- **power:** Battery Power
- **commit:** 553f71e
- **rustc:** rustc 1.95.0 (59807616e 2026-04-14)
- **swiftc:** Apple Swift version 6.4 (swiftlang-6.4.0.34.1 clang-2100.3.34.1)
- **frames por execução:** 600
- **repetições:** 2, em ordem direta e inversa, depois de uma execução de aquecimento por braço; a tabela mostra a mediana
- **tela:** 120 Hz, janela de 1200 x 800 pontos (2400 x 1600 pixels)
- **comando:** `python3 bench/run.py --suite rects`

## Resultados

### `pan`, 1.000 elementos (nenhum mudando por frame)

| Medida | aratu | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: |
| Abertura até o primeiro frame, ms | 97 | 169 | 118 |
| Frames por segundo | 119.3 | 119.4 | 119.8 |
| Intervalo entre frames p99, ms | 9.09 | 9.01 | 8.36 |
| Frames atrasados | 2 | 2 | 1 |
| Trabalho na thread principal p50, µs | 146 | 397 | 279 |
| Trabalho na thread principal p99, µs | 218 | 630 | 489 |
| CPU do processo, s | 0.53 | 0.86 | 0.32 |
| CPU do WindowServer, s | 2.38 | 2.31 | 2.26 |
| Pico de memória, MB | 109 | 173 | 17 |

### `pan`, 10.000 elementos (nenhum mudando por frame)

| Medida | aratu | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: |
| Abertura até o primeiro frame, ms | 101 | 142 | 162 |
| Frames por segundo | 119.2 | 119.5 | 119.1 |
| Intervalo entre frames p99, ms | 9.09 | 9.11 | 10.56 |
| Frames atrasados | 2 | 1 | 6 |
| Trabalho na thread principal p50, µs | 131 | 385 | 1956 |
| Trabalho na thread principal p99, µs | 217 | 616 | 2567 |
| CPU do processo, s | 0.52 | 0.84 | 1.30 |
| CPU do WindowServer, s | 2.36 | 2.31 | 3.57 |
| Pico de memória, MB | 110 | 171 | 27 |

### `pan`, 100.000 elementos (nenhum mudando por frame)

| Medida | aratu | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: |
| Abertura até o primeiro frame, ms | 111 | 162 | 607 |
| Frames por segundo | 119.1 | 119.4 | 116.0 |
| Intervalo entre frames p99, ms | 9.09 | 8.97 | 13.21 |
| Frames atrasados | 2 | 2 | 8 |
| Trabalho na thread principal p50, µs | 128 | 396 | 6443 |
| Trabalho na thread principal p99, µs | 213 | 621 | 8816 |
| CPU do processo, s | 0.52 | 0.88 | 4.63 |
| CPU do WindowServer, s | 2.39 | 2.37 | 7.09 |
| Pico de memória, MB | 119 | 185 | 148 |

### `churn`, 1.000 elementos (1.000 mudando por frame)

| Medida | aratu | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: |
| Abertura até o primeiro frame, ms | 129 | 142 | 145 |
| Frames por segundo | 119.2 | 119.6 | 119.8 |
| Intervalo entre frames p99, ms | 9.01 | 9.02 | 8.37 |
| Frames atrasados | 2 | 1 | 2 |
| Trabalho na thread principal p50, µs | 143 | 414 | 758 |
| Trabalho na thread principal p99, µs | 248 | 670 | 1472 |
| CPU do processo, s | 0.53 | 0.84 | 0.63 |
| CPU do WindowServer, s | 2.39 | 2.35 | 2.61 |
| Pico de memória, MB | 109 | 171 | 17 |

### `churn`, 10.000 elementos (1.000 mudando por frame)

| Medida | aratu | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: |
| Abertura até o primeiro frame, ms | 120 | 130 | 171 |
| Frames por segundo | 119.4 | 119.5 | 119.7 |
| Intervalo entre frames p99, ms | 9.04 | 9.08 | 8.51 |
| Frames atrasados | 2 | 1 | 2 |
| Trabalho na thread principal p50, µs | 142 | 471 | 2365 |
| Trabalho na thread principal p99, µs | 242 | 755 | 3125 |
| CPU do processo, s | 0.54 | 0.90 | 1.53 |
| CPU do WindowServer, s | 2.32 | 2.34 | 3.88 |
| Pico de memória, MB | 114 | 173 | 27 |

### `churn`, 100.000 elementos (1.000 mudando por frame)

| Medida | aratu | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: |
| Abertura até o primeiro frame, ms | 117 | 165 | 673 |
| Frames por segundo | 119.1 | 119.2 | 107.2 |
| Intervalo entre frames p99, ms | 9.00 | 9.11 | 21.83 |
| Frames atrasados | 2 | 2 | 56 |
| Trabalho na thread principal p50, µs | 143 | 494 | 7160 |
| Trabalho na thread principal p99, µs | 234 | 802 | 20841 |
| CPU do processo, s | 0.54 | 0.98 | 5.02 |
| CPU do WindowServer, s | 2.37 | 2.39 | 7.74 |
| Pico de memória, MB | 120 | 182 | 148 |

## Leitura

- **Abertura:** o Aratu chega ao primeiro frame em 97 a 129 ms em todos os tamanhos. O AppKit
  leva de 118 a 145 ms com 1.000 quads e de 607 a 673 ms com 100 mil.
- **Trabalho na thread principal:** de 128 a 146 µs no Aratu, qualquer que seja o tamanho. No
  AppKit, 279 µs com 1.000 quads parados, 758 µs com 1.000 em movimento e 7.160 µs com 100 mil.
- **CPU do processo:** o Aratu fica em 0,52 a 0,54 s em todos os casos. Perde só com 1.000
  quads que não se mexem (0,53 contra 0,32 s); ganha nos outros cinco, de 0,53 contra 0,63 s
  até 0,54 contra 5,02 s.
- **Memória:** perde até 10 mil quads (109 contra 17 MB, 110 contra 27 MB) e ganha com 100 mil
  (119 contra 148 MB).
- **Cadência:** o p99 do intervalo entre frames do Aratu fica em 9,0 a 9,1 ms. O do AppKit é
  8,4 ms com 1.000 quads, 8,5 a 10,6 ms com 10 mil e 13 a 22 ms com 100 mil.
- **WindowServer:** com o Aratu ele gasta de 2,3 a 2,4 s em qualquer tamanho. Com o AppKit,
  3,6 a 3,9 s com 10 mil quads e 7,1 a 7,7 s com 100 mil: parte do custo das camadas nativas
  não aparece na conta do processo.

A CPU do caso em que o Aratu perde é o piso de apresentar por `CAMetalLayer`, medido em
`2026-12-19-macos-tiles.md`; a proposta para sair dele é o ADR-0009.
