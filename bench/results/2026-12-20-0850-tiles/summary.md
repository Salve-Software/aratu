- **date:** 2026-12-20 08:50 -0300
- **machine:** Apple M4
- **model:** Mac16,1
- **os:** macOS 26.6.2
- **power:** AC Power
- **commit:** 9cd2919
- **rustc:** rustc 1.95.0 (59807616e 2026-04-14)
- **swiftc:** Apple Swift version 6.4 (swiftlang-6.4.0.34.1 clang-2100.3.34.1)
- **frames por execução:** 600
- **repetições:** 3, em ordem direta e inversa, depois de uma execução de aquecimento por braço; a tabela mostra a mediana

### `flip`, 180 elementos (8 mudando por frame)

| Medida | aratu | aratu-metal | aratu-wgpu | appkit-tiles |
| --- | ---: | ---: | ---: | ---: |
| Abertura até o primeiro frame, ms | 110 | 103 | 136 | 110 |
| Frames por segundo | 119.4 | 119.4 | 119.1 | 120.0 |
| Intervalo entre frames p99, ms | 8.45 | 8.81 | 8.83 | 8.39 |
| Frames atrasados | 1 | 1 | 1 | 0 |
| Trabalho na thread principal p50, µs | 220 | 242 | 533 | 416 |
| Trabalho na thread principal p99, µs | 395 | 346 | 796 | 746 |
| CPU do processo, s | 0.50 | 0.63 | 1.00 | 0.38 |
| CPU do WindowServer, s | 2.47 | 2.39 | 2.42 | 2.47 |
| Pico de memória, MB | 95 | 89 | 141 | 17 |

### `flip`, 1.800 elementos (8 mudando por frame)

| Medida | aratu | aratu-metal | aratu-wgpu | appkit-tiles |
| --- | ---: | ---: | ---: | ---: |
| Abertura até o primeiro frame, ms | 110 | 113 | 130 | 134 |
| Frames por segundo | 119.2 | 119.0 | 119.3 | 119.7 |
| Intervalo entre frames p99, ms | 8.47 | 9.10 | 8.94 | 8.40 |
| Frames atrasados | 1 | 4 | 1 | 1 |
| Trabalho na thread principal p50, µs | 269 | 299 | 654 | 713 |
| Trabalho na thread principal p99, µs | 472 | 435 | 933 | 1438 |
| CPU do processo, s | 0.53 | 0.66 | 1.09 | 0.60 |
| CPU do WindowServer, s | 2.48 | 2.43 | 2.39 | 2.30 |
| Pico de memória, MB | 99 | 93 | 145 | 18 |
