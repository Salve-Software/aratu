- **date:** 2026-12-20 09:17 -0300
- **machine:** Apple M4
- **model:** Mac16,1
- **os:** macOS 26.6.2
- **power:** AC Power
- **commit:** fccf133
- **rustc:** rustc 1.95.0 (59807616e 2026-04-14)
- **swiftc:** Apple Swift version 6.4 (swiftlang-6.4.0.34.1 clang-2100.3.34.1)
- **execuções repetidas por perturbação:** 0
- **frames por execução:** 600
- **repetições:** 2, em ordem direta e inversa, depois de uma execução de aquecimento por braço; a tabela mostra a mediana

### `churn`, 1.000 elementos (1.000 mudando por frame)

| Medida | aratu | aratu-metal | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: | ---: |
| Abertura até o primeiro frame, ms | 94 | 105 | 143 | 129 |
| Frames por segundo | 119.3 | 119.4 | 119.4 | 119.7 |
| Intervalo entre frames p99, ms | 8.51 | 9.29 | 8.61 | 8.36 |
| Frames atrasados | 2 | 1 | 2 | 2 |
| Trabalho na thread principal p50, µs | 134 | 146 | 458 | 708 |
| Trabalho na thread principal p99, µs | 244 | 212 | 687 | 1162 |
| CPU do processo, s | 0.46 | 0.58 | 0.98 | 0.63 |
| CPU do WindowServer, s | 2.37 | 2.43 | 2.44 | 2.63 |
| Pico de memória, MB | 124 | 109 | 174 | 17 |

### `churn`, 10.000 elementos (1.000 mudando por frame)

| Medida | aratu | aratu-metal | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: | ---: |
| Abertura até o primeiro frame, ms | 108 | 117 | 128 | 157 |
| Frames por segundo | 119.3 | 119.4 | 119.4 | 119.4 |
| Intervalo entre frames p99, ms | 8.58 | 8.87 | 8.53 | 8.46 |
| Frames atrasados | 2 | 2 | 1 | 2 |
| Trabalho na thread principal p50, µs | 142 | 146 | 523 | 2331 |
| Trabalho na thread principal p99, µs | 261 | 221 | 787 | 3113 |
| CPU do processo, s | 0.48 | 0.60 | 1.01 | 1.50 |
| CPU do WindowServer, s | 2.34 | 2.45 | 2.46 | 3.73 |
| Pico de memória, MB | 126 | 114 | 172 | 27 |

### `churn`, 100.000 elementos (1.000 mudando por frame)

| Medida | aratu | aratu-metal | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: | ---: |
| Abertura até o primeiro frame, ms | 106 | 128 | 185 | 700 |
| Frames por segundo | 119.5 | 119.1 | 119.4 | 105.4 |
| Intervalo entre frames p99, ms | 8.48 | 9.07 | 8.85 | 21.84 |
| Frames atrasados | 1 | 2 | 2 | 46 |
| Trabalho na thread principal p50, µs | 147 | 153 | 549 | 7232 |
| Trabalho na thread principal p99, µs | 266 | 242 | 737 | 20930 |
| CPU do processo, s | 0.50 | 0.61 | 1.09 | 4.97 |
| CPU do WindowServer, s | 2.40 | 2.40 | 2.48 | 7.58 |
| Pico de memória, MB | 138 | 120 | 184 | 148 |
