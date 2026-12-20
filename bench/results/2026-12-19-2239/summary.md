- **date:** 2026-12-19 22:39 -0300
- **machine:** Apple M4
- **model:** Mac16,1
- **os:** macOS 26.6.2
- **power:** Battery Power
- **commit:** 458e82f
- **rustc:** rustc 1.95.0 (59807616e 2026-04-14)
- **swiftc:** Apple Swift version 6.4 (swiftlang-6.4.0.34.1 clang-2100.3.34.1)
- **frames por execução:** 600
- **repetições:** 2, em ordem direta e inversa; a tabela mostra a mediana

### `pan`, 1.000 quads (nenhum em movimento por frame)

| Medida | aratu | appkit-layers |
| --- | ---: | ---: |
| Abertura até o primeiro frame, ms | 550 | 282 |
| Frames por segundo | 118.6 | 119.9 |
| Intervalo entre frames p99, ms | 9.20 | 8.36 |
| Frames atrasados | 2 | 0 |
| Trabalho na thread principal p50, µs | 388 | 304 |
| Trabalho na thread principal p99, µs | 636 | 463 |
| CPU do processo, s | 0.93 | 0.34 |
| CPU do WindowServer, s | 2.45 | 2.38 |
| Pico de memória, MB | 178 | 17 |

### `pan`, 10.000 quads (nenhum em movimento por frame)

| Medida | aratu | appkit-layers |
| --- | ---: | ---: |
| Abertura até o primeiro frame, ms | 126 | 152 |
| Frames por segundo | 119.6 | 119.7 |
| Intervalo entre frames p99, ms | 9.04 | 8.36 |
| Frames atrasados | 2 | 2 |
| Trabalho na thread principal p50, µs | 378 | 1932 |
| Trabalho na thread principal p99, µs | 614 | 2504 |
| CPU do processo, s | 0.82 | 1.29 |
| CPU do WindowServer, s | 2.29 | 3.40 |
| Pico de memória, MB | 175 | 26 |

### `pan`, 100.000 quads (nenhum em movimento por frame)

| Medida | aratu | appkit-layers |
| --- | ---: | ---: |
| Abertura até o primeiro frame, ms | 157 | 609 |
| Frames por segundo | 119.5 | 116.2 |
| Intervalo entre frames p99, ms | 8.98 | 12.07 |
| Frames atrasados | 1 | 6 |
| Trabalho na thread principal p50, µs | 394 | 6701 |
| Trabalho na thread principal p99, µs | 606 | 8591 |
| CPU do processo, s | 0.86 | 4.92 |
| CPU do WindowServer, s | 2.38 | 7.18 |
| Pico de memória, MB | 184 | 148 |

### `churn`, 1.000 quads (1.000 em movimento por frame)

| Medida | aratu | appkit-layers |
| --- | ---: | ---: |
| Abertura até o primeiro frame, ms | 136 | 130 |
| Frames por segundo | 119.7 | 119.9 |
| Intervalo entre frames p99, ms | 9.02 | 8.36 |
| Frames atrasados | 1 | 0 |
| Trabalho na thread principal p50, µs | 432 | 999 |
| Trabalho na thread principal p99, µs | 694 | 1191 |
| CPU do processo, s | 0.89 | 0.64 |
| CPU do WindowServer, s | 2.33 | 2.62 |
| Pico de memória, MB | 172 | 17 |

### `churn`, 10.000 quads (1.000 em movimento por frame)

| Medida | aratu | appkit-layers |
| --- | ---: | ---: |
| Abertura até o primeiro frame, ms | 145 | 156 |
| Frames por segundo | 119.5 | 119.0 |
| Intervalo entre frames p99, ms | 9.02 | 8.50 |
| Frames atrasados | 2 | 3 |
| Trabalho na thread principal p50, µs | 468 | 2524 |
| Trabalho na thread principal p99, µs | 753 | 3110 |
| CPU do processo, s | 0.90 | 1.60 |
| CPU do WindowServer, s | 2.35 | 3.97 |
| Pico de memória, MB | 176 | 27 |

### `churn`, 100.000 quads (1.000 em movimento por frame)

| Medida | aratu | appkit-layers |
| --- | ---: | ---: |
| Abertura até o primeiro frame, ms | 155 | 605 |
| Frames por segundo | 119.4 | 107.1 |
| Intervalo entre frames p99, ms | 8.99 | 20.88 |
| Frames atrasados | 2 | 67 |
| Trabalho na thread principal p50, µs | 493 | 7557 |
| Trabalho na thread principal p99, µs | 786 | 19801 |
| CPU do processo, s | 0.96 | 6.21 |
| CPU do WindowServer, s | 2.32 | 9.08 |
| Pico de memória, MB | 181 | 148 |
