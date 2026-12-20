- **date:** 2026-12-19 23:54 -0300
- **machine:** Apple M4
- **model:** Mac16,1
- **os:** macOS 26.6.2
- **power:** Battery Power
- **commit:** 0cff0d8
- **rustc:** rustc 1.95.0 (59807616e 2026-04-14)
- **swiftc:** Apple Swift version 6.4 (swiftlang-6.4.0.34.1 clang-2100.3.34.1)
- **frames por execução:** 600
- **repetições:** 3, em ordem direta e inversa, depois de uma execução de aquecimento por braço; a tabela mostra a mediana

### `flip`, 180 elementos (8 mudando por frame)

| Medida | aratu | aratu-wgpu | appkit-tiles |
| --- | ---: | ---: | ---: |
| Abertura até o primeiro frame, ms | 105 | 151 | 134 |
| Frames por segundo | 119.3 | 119.4 | 119.8 |
| Intervalo entre frames p99, ms | 8.98 | 9.05 | 8.36 |
| Frames atrasados | 2 | 1 | 1 |
| Trabalho na thread principal p50, µs | 245 | 505 | 400 |
| Trabalho na thread principal p99, µs | 361 | 819 | 703 |
| CPU do processo, s | 0.54 | 0.90 | 0.38 |
| CPU do WindowServer, s | 2.44 | 2.38 | 2.39 |
| Pico de memória, MB | 90 | 142 | 17 |

### `flip`, 1.800 elementos (8 mudando por frame)

| Medida | aratu | aratu-wgpu | appkit-tiles |
| --- | ---: | ---: | ---: |
| Abertura até o primeiro frame, ms | 121 | 162 | 135 |
| Frames por segundo | 119.3 | 119.4 | 119.9 |
| Intervalo entre frames p99, ms | 9.00 | 9.01 | 8.39 |
| Frames atrasados | 1 | 1 | 1 |
| Trabalho na thread principal p50, µs | 336 | 652 | 735 |
| Trabalho na thread principal p99, µs | 527 | 1053 | 1463 |
| CPU do processo, s | 0.61 | 1.00 | 0.58 |
| CPU do WindowServer, s | 2.44 | 2.37 | 2.29 |
| Pico de memória, MB | 94 | 145 | 18 |
