# Aratu com backend Metal contra AppKit no macOS: cenário `rects`

**Data:** 2026-12-19. **Dados brutos:** `bench/results/2026-12-19-2254/`.

Segunda rodada, depois do backend Metal (ADR-0005). Continua sendo sinal, não veredito: é um
Mac, o build é `--release`, foram duas repetições e o notebook estava na bateria. Os braços e
o método são os de `2026-12-19-macos-rects.md`, mais um: `aratu-wgpu` é o mesmo exemplo com
`--backend wgpu`.

## Condições

- **date:** 2026-12-19 22:54 -0300
- **machine:** Apple M4
- **model:** Mac16,1
- **os:** macOS 26.6.2
- **power:** Battery Power
- **commit:** ec5db40
- **rustc:** rustc 1.95.0 (59807616e 2026-04-14)
- **swiftc:** Apple Swift version 6.4 (swiftlang-6.4.0.34.1 clang-2100.3.34.1)
- **tela:** 120 Hz, janela de 1200 x 800 pontos (2400 x 1600 pixels)
- **execução:** 600 frames, 2 repetições em ordem direta e inversa; as tabelas mostram a mediana
- **comando:** `python3 bench/run.py`

## Resultados

### `pan`, 1.000 quads (nenhum em movimento por frame)

| Medida | aratu | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: |
| Abertura até o primeiro frame, ms | 264 | 158 | 279 |
| Frames por segundo | 118.7 | 119.6 | 120.0 |
| Intervalo entre frames p99, ms | 9.00 | 9.01 | 8.36 |
| Frames atrasados | 2 | 1 | 1 |
| Trabalho na thread principal p50, µs | 127 | 392 | 285 |
| Trabalho na thread principal p99, µs | 218 | 585 | 468 |
| CPU do processo, s | 0.52 | 0.84 | 0.33 |
| CPU do WindowServer, s | 2.38 | 2.36 | 2.35 |
| Pico de memória, MB | 109 | 175 | 17 |

### `pan`, 10.000 quads (nenhum em movimento por frame)

| Medida | aratu | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: |
| Abertura até o primeiro frame, ms | 108 | 136 | 152 |
| Frames por segundo | 119.2 | 119.5 | 119.2 |
| Intervalo entre frames p99, ms | 9.09 | 9.05 | 8.46 |
| Frames atrasados | 2 | 1 | 2 |
| Trabalho na thread principal p50, µs | 126 | 389 | 1899 |
| Trabalho na thread principal p99, µs | 211 | 635 | 2444 |
| CPU do processo, s | 0.50 | 0.85 | 1.25 |
| CPU do WindowServer, s | 2.35 | 2.33 | 3.38 |
| Pico de memória, MB | 110 | 171 | 27 |

### `pan`, 100.000 quads (nenhum em movimento por frame)

| Medida | aratu | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: |
| Abertura até o primeiro frame, ms | 124 | 153 | 669 |
| Frames por segundo | 118.9 | 119.5 | 116.9 |
| Intervalo entre frames p99, ms | 9.03 | 9.16 | 11.43 |
| Frames atrasados | 3 | 2 | 6 |
| Trabalho na thread principal p50, µs | 129 | 408 | 6607 |
| Trabalho na thread principal p99, µs | 211 | 628 | 8305 |
| CPU do processo, s | 0.52 | 0.90 | 4.71 |
| CPU do WindowServer, s | 2.42 | 2.35 | 6.96 |
| Pico de memória, MB | 119 | 182 | 148 |

### `churn`, 1.000 quads (1.000 em movimento por frame)

| Medida | aratu | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: |
| Abertura até o primeiro frame, ms | 104 | 148 | 138 |
| Frames por segundo | 119.3 | 119.4 | 119.9 |
| Intervalo entre frames p99, ms | 9.07 | 9.11 | 8.36 |
| Frames atrasados | 2 | 2 | 2 |
| Trabalho na thread principal p50, µs | 143 | 438 | 997 |
| Trabalho na thread principal p99, µs | 251 | 729 | 1212 |
| CPU do processo, s | 0.50 | 0.90 | 0.64 |
| CPU do WindowServer, s | 2.33 | 2.35 | 2.61 |
| Pico de memória, MB | 109 | 175 | 17 |

### `churn`, 10.000 quads (1.000 em movimento por frame)

| Medida | aratu | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: |
| Abertura até o primeiro frame, ms | 103 | 140 | 158 |
| Frames por segundo | 119.4 | 119.5 | 119.7 |
| Intervalo entre frames p99, ms | 9.06 | 9.06 | 8.53 |
| Frames atrasados | 1 | 1 | 2 |
| Trabalho na thread principal p50, µs | 144 | 475 | 2393 |
| Trabalho na thread principal p99, µs | 258 | 764 | 3108 |
| CPU do processo, s | 0.51 | 0.91 | 1.51 |
| CPU do WindowServer, s | 2.37 | 2.33 | 3.83 |
| Pico de memória, MB | 110 | 176 | 26 |

### `churn`, 100.000 quads (1.000 em movimento por frame)

| Medida | aratu | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: |
| Abertura até o primeiro frame, ms | 117 | 159 | 597 |
| Frames por segundo | 118.9 | 119.1 | 108.1 |
| Intervalo entre frames p99, ms | 9.07 | 8.99 | 20.23 |
| Frames atrasados | 2 | 2 | 48 |
| Trabalho na thread principal p50, µs | 147 | 484 | 7470 |
| Trabalho na thread principal p99, µs | 242 | 761 | 17847 |
| CPU do processo, s | 0.53 | 0.94 | 5.38 |
| CPU do WindowServer, s | 2.42 | 2.38 | 7.98 |
| Pico de memória, MB | 119 | 185 | 148 |

## Leitura

**O backend Metal contra o wgpu, com 1.000 quads:** trabalho na thread principal de 392 µs
para 127 µs, CPU do processo de 0,84 s para 0,52 s, memória de 175 MB para 109 MB.

**Contra o AppKit, o Aratu agora ganha em:**

- trabalho na thread principal em todos os tamanhos (127 µs contra 285 µs com 1.000 quads;
  129 µs contra 6.607 µs com 100 mil)
- CPU do processo sempre que os quads se mexem: 0,50 s contra 0,64 s no `churn` com 1.000
- tudo, inclusive memória, com 100 mil quads

**E ainda perde em:**

- **CPU do processo quando a cena só se desloca**, com 1.000 quads: 0,52 s contra 0,33 s.
- **Memória** até 10 mil quads: 109 MB contra 17 MB.
- **Regularidade do intervalo entre frames:** p99 de 9,0 ms contra 8,4 ms. Nenhum dos dois
  perde frames; a diferença é no instante em que o laço acorda.

## CPU por frame, sem a abertura

Rodando 300 e 2.100 frames e dividindo a diferença, com 1.000 quads no `pan`:

| Por frame | aratu (Metal) | appkit-layers |
| --------- | ------------: | ------------: |
| user      | 333 µs        | 361 µs        |
| sys       | 294 µs        | 83 µs         |
| total     | 628 µs        | 444 µs        |

O tempo de usuário já é menor que o do AppKit. O que sobra é tempo de kernel: pegar o
drawable, enviar o command buffer e apresentar. Deslocar uma cena parada é o melhor caso do
Core Animation, porque o app só avisa o compositor e quem desenha é o WindowServer.

## O piso de memória

Um app Swift mínimo com uma janela `CAMetalLayer` do mesmo tamanho, que só limpa a tela,
ocupa 101 MB: 49 MB de um pool do driver da GPU em blocos de 2 MB, 30 MB dos dois drawables e
o resto de AppKit. O pool de 49 MB não muda com o tamanho da janela (medido em 600 x 400 e em
393 x 852). O Aratu com Metal ocupa 109 MB, ou seja, está a 8 MB do piso de qualquer app que
desenha a própria janela com Metal neste Mac. O app de CALayers fica em 15 MB porque quem
guarda os pixels dele é o WindowServer.

Esse piso é do macOS neste hardware. No iOS ele precisa ser medido em aparelho.

## Uma ressalva sobre o trabalho na thread principal do AppKit

Nesta rodada, o observador que fecha a medição do braço AppKit tinha ordem 0 no run loop, e o
Core Animation registra o dele com ordem 2.000.000. Se o commit da transação acontecer nesse
observador, e não dentro do `CATransaction.commit()` explícito do callback, o número da linha
"Trabalho na thread principal" do AppKit está subestimado. O CPU do processo, medido de fora,
não é afetado. O braço já foi corrigido para rodar por último; falta repetir a rodada.

## O que fazer

- Medir no iOS, em aparelho, antes de qualquer conclusão sobre memória.
- Para rolagem de cena parada, avaliar entregar o deslocamento ao compositor do sistema em vez
  de redesenhar: é o que o `UIScrollView` faz, e é onde o nativo ganha.
- Laço dirigido por display link, para o intervalo entre frames.
