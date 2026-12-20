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
