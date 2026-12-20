- **date:** 2026-12-20 09:22 -0300
- **machine:** Apple M4
- **model:** Mac16,1
- **os:** macOS 26.6.2
- **power:** AC Power
- **commit:** fccf133
- **rustc:** rustc 1.95.0 (59807616e 2026-04-14)
- **swiftc:** Apple Swift version 6.4 (swiftlang-6.4.0.34.1 clang-2100.3.34.1)
- **execuções repetidas por perturbação:** 4
- **frames por execução:** 600
- **repetições:** 3, em ordem direta e inversa, depois de uma execução de aquecimento por braço; a tabela mostra a mediana

### `pan`, 1.000 elementos (nenhum mudando por frame)

| Medida | aratu | aratu-metal | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: | ---: |
| Abertura até o primeiro frame, ms | 117 | 105 | 148 | 116 |
| Frames por segundo | 118.9 | 119.2 | 119.6 | 119.6 |
| Intervalo entre frames p99, ms | 8.62 | 8.96 | 8.67 | 8.36 |
| Frames atrasados | 3 | 3 | 1 | 2 |
| Trabalho na thread principal p50, µs | 137 | 126 | 420 | 271 |
| Trabalho na thread principal p99, µs | 223 | 198 | 598 | 505 |
| CPU do processo, s | 0.49 | 0.55 | 0.94 | 0.32 |
| CPU do WindowServer, s | 2.34 | 2.40 | 2.44 | 2.26 |
| Pico de memória, MB | 124 | 109 | 170 | 17 |

### `pan`, 10.000 elementos (nenhum mudando por frame)

| Medida | aratu | aratu-metal | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: | ---: |
| Abertura até o primeiro frame, ms | 112 | 105 | 163 | 159 |
| Frames por segundo | 119.1 | 119.2 | 119.2 | 119.1 |
| Intervalo entre frames p99, ms | 8.49 | 8.99 | 8.94 | 8.38 |
| Frames atrasados | 2 | 2 | 1 | 3 |
| Trabalho na thread principal p50, µs | 113 | 125 | 398 | 1872 |
| Trabalho na thread principal p99, µs | 213 | 192 | 642 | 2296 |
| CPU do processo, s | 0.46 | 0.55 | 0.89 | 1.24 |
| CPU do WindowServer, s | 2.30 | 2.31 | 2.32 | 3.25 |
| Pico de memória, MB | 125 | 110 | 173 | 27 |

### `pan`, 100.000 elementos (nenhum mudando por frame)

| Medida | aratu | aratu-metal | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: | ---: |
| Abertura até o primeiro frame, ms | 140 | 150 | 182 | 640 |
| Frames por segundo | 119.1 | 118.7 | 119.0 | 113.4 |
| Intervalo entre frames p99, ms | 8.54 | 9.79 | 9.61 | 13.95 |
| Frames atrasados | 2 | 3 | 3 | 9 |
| Trabalho na thread principal p50, µs | 140 | 142 | 431 | 6986 |
| Trabalho na thread principal p99, µs | 220 | 210 | 655 | 11252 |
| CPU do processo, s | 0.52 | 0.62 | 1.01 | 5.27 |
| CPU do WindowServer, s | 2.38 | 2.40 | 2.44 | 7.51 |
| Pico de memória, MB | 135 | 120 | 183 | 149 |
