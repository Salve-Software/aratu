- **date:** 2026-12-20 09:00 -0300
- **machine:** Apple M4
- **model:** Mac16,1
- **os:** macOS 26.6.2
- **power:** AC Power
- **commit:** bfd9f56
- **rustc:** rustc 1.95.0 (59807616e 2026-04-14)
- **swiftc:** Apple Swift version 6.4 (swiftlang-6.4.0.34.1 clang-2100.3.34.1)
- **execuções repetidas por perturbação:** 1
- **frames por execução:** 600
- **repetições:** 3, em ordem direta e inversa, depois de uma execução de aquecimento por braço; a tabela mostra a mediana

### `flip`, 180 elementos (8 mudando por frame)

| Medida | aratu | aratu-metal | aratu-wgpu | appkit-tiles |
| --- | ---: | ---: | ---: | ---: |
| Abertura até o primeiro frame, ms | 104 | 107 | 146 | 119 |
| Frames por segundo | 119.5 | 119.1 | 119.3 | 119.9 |
| Intervalo entre frames p99, ms | 8.42 | 9.15 | 8.43 | 8.37 |
| Frames atrasados | 1 | 3 | 1 | 0 |
| Trabalho na thread principal p50, µs | 227 | 230 | 514 | 345 |
| Trabalho na thread principal p99, µs | 393 | 381 | 846 | 734 |
| CPU do processo, s | 0.54 | 0.62 | 0.98 | 0.36 |
| CPU do WindowServer, s | 2.34 | 2.28 | 2.25 | 2.27 |
| Pico de memória, MB | 96 | 90 | 142 | 17 |

### `flip`, 1.800 elementos (8 mudando por frame)

| Medida | aratu | aratu-metal | aratu-wgpu | appkit-tiles |
| --- | ---: | ---: | ---: | ---: |
| Abertura até o primeiro frame, ms | 113 | 110 | 155 | 116 |
| Frames por segundo | 119.3 | 118.6 | 119.2 | 119.9 |
| Intervalo entre frames p99, ms | 8.52 | 9.94 | 8.58 | 8.41 |
| Frames atrasados | 1 | 4 | 2 | 0 |
| Trabalho na thread principal p50, µs | 280 | 270 | 634 | 726 |
| Trabalho na thread principal p99, µs | 515 | 422 | 848 | 1532 |
| CPU do processo, s | 0.55 | 0.64 | 1.05 | 0.59 |
| CPU do WindowServer, s | 2.33 | 2.31 | 2.42 | 2.20 |
| Pico de memória, MB | 99 | 94 | 145 | 18 |
