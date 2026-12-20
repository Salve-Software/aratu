# Aratu contra AppKit no macOS: cenário `rects`

**Data:** 2026-12-19. **Dados brutos:** `bench/results/2026-12-19-2239/`.

Primeiro sinal, não veredito. É um Mac, não um celular; o build é `--release`, não `ship`;
foram só duas repetições, e o notebook estava na bateria.

## Condições

- **date:** 2026-12-19 22:39 -0300
- **machine:** Apple M4
- **model:** Mac16,1
- **os:** macOS 26.6.2
- **power:** Battery Power
- **commit:** 458e82f
- **rustc:** rustc 1.95.0 (59807616e 2026-04-14)
- **swiftc:** Apple Swift version 6.4 (swiftlang-6.4.0.34.1 clang-2100.3.34.1)
- **tela:** 120 Hz, janela de 1200 x 800 pontos (2400 x 1600 pixels)
- **execução:** 600 frames, 2 repetições em ordem direta e inversa; as tabelas mostram a mediana
- **comando:** `python3 bench/run.py`

## O que cada braço faz

O cenário é o mesmo: um tabuleiro de quads de 20 x 20 com canto arredondado, que se desloca
inteiro numa curva, e um quad maior que gira por cima. No `churn`, além disso, 1.000 quads
mudam de posição a cada frame.

- **aratu:** `examples/rects`, em modo `--auto`. Duas camadas, dois draw calls.
- **appkit-layers:** `bench/macos/appkit-layers`. Um `CALayer` por quad, com `cornerRadius` e
  borda, todos filhos de uma camada que é movida por `position`. `CADisplayLink` a 120 Hz,
  animações implícitas desligadas. É como o Core Animation compõe qualquer tela nativa.

## Como é medido

- **De fora, igual para os dois:** `/usr/bin/time -l` dá o CPU do processo (user + sys) e o
  pico de memória; o `cputime` do WindowServer antes e depois dá o trabalho que foi parar no
  compositor; a abertura vai do `exec` até o processo imprimir `first-frame`.
- **De dentro:** intervalo entre frames e trabalho na thread principal por frame. No AppKit, o
  trabalho vai do início do callback até o run loop ficar ocioso, o que inclui o commit do
  Core Animation.
- **Frame atrasado:** intervalo maior que 1,5 vez a mediana.

## Resultados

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

## Leitura

**Onde o Aratu ganha: escala.** O trabalho dele por frame não depende do tamanho da cena.

| 100 mil quads, `churn`              | aratu | appkit-layers |
| ----------------------------------- | ----: | ------------: |
| Trabalho na thread principal p50    | 0,49 ms | 7,56 ms     |
| CPU do processo                     | 0,96 s  | 6,21 s      |
| CPU do WindowServer                 | 2,32 s  | 9,08 s      |
| Frames atrasados                    | 2       | 67          |
| Abertura                            | 155 ms  | 605 ms      |

Com 10 mil quads a vantagem já aparece: 0,38 ms contra 1,93 ms na thread principal.

**Onde o Aratu perde: tela de tamanho real.** Com 1.000 quads, que é o que uma tela de app
tem, o nativo ganha em três medidas.

| 1.000 quads, `pan`                  | aratu  | appkit-layers |
| ----------------------------------- | -----: | ------------: |
| CPU do processo                     | 0,93 s | 0,34 s        |
| Pico de memória                     | 178 MB | 17 MB         |
| Intervalo entre frames p99          | 9,20 ms | 8,36 ms      |

**Empate:** abertura em cena pequena (130 a 150 ms nos dois) e CPU do WindowServer com 1.000
quads.

## Por que perdemos

**Memória.** O `footprint` do processo com 1.000 quads soma 162 MB: 89 MB de memória de GPU
que não depende nem da cena nem da janela, 45 MB dos três drawables de 2400 x 1600, e 12 MB de
malloc. Os 89 MB aparecem no primeiro `write_buffer` seguido de `submit`, em blocos de 2 MB.
Num processo Metal puro, o mesmo padrão só aparece quando o destino de uma cópia é um buffer
com `storageModePrivate`: 40 MB com privado, nada com compartilhado, e o processo inteiro fica
em 5 MB. O wgpu cria como privado todo buffer que não é mapeável, e a feature
`MAPPABLE_PRIMARY_BUFFERS` não mudou o resultado.

**CPU.** O frame faz quase nada e custa 0,4 ms na thread principal, mais o trabalho das
threads auxiliares do wgpu: cerca de 0,9 s de CPU por 600 frames. O AppKit, para mover uma
camada, quase não trabalha no processo.

**Cadência.** O laço do Aratu pede o próximo frame com `request_redraw` e bloqueia em
`get_current_texture`. O AppKit é chamado por display link. Nosso p99 fica 0,6 ms acima.

## O que fazer

Backend Metal direto no lugar do wgpu nas plataformas Apple, com buffers compartilhados
escritos sem cópia intermediária, dois drawables em vez de três, e laço dirigido por display
link. A meta é ganhar do `appkit-layers` também com 1.000 quads, nas três medidas acima.
Registrado como ADR-0005.

## Limites desta medição

- O CPU do WindowServer inclui tudo o que estava na tela, não só o braço. Serve para comparar
  os braços entre si, não como valor absoluto.
- O braço do Core Animation não enxerga frame perdido dentro do servidor de render; o número
  de frames atrasados dele é um piso.
- A primeira execução depois de recompilar abriu em 550 ms (aratu) e 282 ms (appkit), contra
  130 a 150 ms nas seguintes. Com duas repetições, isso puxa a mediana de abertura do
  `pan` com 1.000 quads para cima.
- Falta o braço SwiftUI, e falta medir em aparelho.
