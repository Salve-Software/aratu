- **date:** 2026-12-19 23:27 -0300
- **machine:** Apple M4
- **model:** Mac16,1
- **os:** macOS 26.6.2
- **power:** Battery Power
- **commit:** 62079d2
- **rustc:** rustc 1.95.0 (59807616e 2026-04-14)
- **swiftc:** Apple Swift version 6.4 (swiftlang-6.4.0.34.1 clang-2100.3.34.1)
- **frames por execução:** 600
- **repetições:** 2, em ordem direta e inversa; a tabela mostra a mediana

### `flip`, 180 elementos (8 mudando por frame)

| Medida | aratu | aratu-wgpu | appkit-tiles |
| --- | ---: | ---: | ---: |
| Abertura até o primeiro frame, ms | 357 | 208 | 232 |
| Frames por segundo | 119.0 | 119.2 | 119.9 |
| Intervalo entre frames p99, ms | 9.09 | 9.14 | 8.37 |
| Frames atrasados | 2 | 2 | 0 |
| Trabalho na thread principal p50, µs | 373 | 639 | 431 |
| Trabalho na thread principal p99, µs | 595 | 1062 | 746 |
| CPU do processo, s | 0.69 | 1.06 | 0.41 |
| CPU do WindowServer, s | 2.42 | 2.35 | 2.40 |
| Pico de memória, MB | 90 | 143 | 17 |

### `flip`, 1.800 elementos (8 mudando por frame)

| Medida | aratu | aratu-wgpu | appkit-tiles |
| --- | ---: | ---: | ---: |
| Abertura até o primeiro frame, ms | 159 | 211 | 140 |
| Frames por segundo | 119.1 | 118.9 | 119.8 |
| Intervalo entre frames p99, ms | 9.05 | 9.13 | 8.38 |
| Frames atrasados | 2 | 2 | 2 |
| Trabalho na thread principal p50, µs | 1801 | 1934 | 691 |
| Trabalho na thread principal p99, µs | 3443 | 3547 | 1374 |
| CPU do processo, s | 1.50 | 1.75 | 0.57 |
| CPU do WindowServer, s | 2.37 | 2.34 | 2.30 |
| Pico de memória, MB | 94 | 148 | 18 |
