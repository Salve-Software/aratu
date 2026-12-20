# Aratu contra AppKit no macOS: cenário `tiles`

**Data:** 2026-12-19. **Dados brutos:** `bench/results/2026-12-19-2354-tiles/` (depois das
correções desta rodada) e `bench/results/2026-12-19-2327-tiles/` (antes delas).

Primeira comparação de uma tela feita de elementos, com layout, texto e signals, e não só de
quads soltos. Continua sendo sinal, não veredito: é um Mac, na bateria, com três repetições.

## O que cada braço faz

A mesma tela nos dois: um cabeçalho com título e um contador de texto, uma barra, e uma grade
de ladrilhos de 44 pontos. A cada frame, 8 ladrilhos trocam de cor e o contador muda.

- **aratu** é `examples/tiles` com o backend Metal; **aratu-wgpu** é o mesmo com `--backend wgpu`.
- **appkit-tiles** é `bench/macos/appkit-tiles`: uma `CALayer` por ladrilho, `CATextLayer` no
  título e no contador, tudo trocado dentro de uma `CATransaction` sem animação, num
  `CADisplayLink` a 120 Hz. A contagem de acesos é mantida somando e subtraindo; no Aratu ela
  é um `memo` que lê todos os ladrilhos.

## Condições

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
- **tela:** 120 Hz, janela de 432 x 900 pontos (864 x 1800 pixels)
- **comando:** `python3 bench/run.py --suite tiles --reps 3`

## Resultados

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

## Leitura

**Onde o Aratu ganha.** Abertura até o primeiro frame (105 contra 134 ms) e trabalho na thread
principal: 245 contra 400 µs com 180 ladrilhos, 336 contra 735 µs com 1.800, e a cauda segue a
mesma proporção (p99 de 361 contra 703 µs, e 527 contra 1.463 µs).

**Onde perde.** CPU do processo com poucos elementos (0,54 contra 0,38 s), memória (90 contra
17 MB) e cadência (p99 do intervalo de 8,98 contra 8,36 ms). Com 1.800 ladrilhos a CPU do
processo fica perto do empate (0,61 contra 0,58 s).

## O que esta rodada corrigiu

A primeira execução deste cenário mostrou o Aratu perdendo feio com 1.800 ladrilhos. Eram três
custos que cresciam com o tamanho da tela, e não com o tamanho da mudança:

| Trabalho na thread principal p50 | antes | depois |
| --- | ---: | ---: |
| 180 ladrilhos | 373 µs | 245 µs |
| 1.800 ladrilhos | 1.801 µs | 336 µs |

- **Signals.** Cada leitura rastreada era uma busca linear na lista de fontes, e cada nova
  execução desfazia e refazia todas as assinaturas. Com 1.800 ladrilhos, o estágio de
  atualização, que inclui o `memo` que conta os acesos, custava 1,41 ms por frame; passou a
  0,25 ms. Agora as dependências são arestas num arena, e uma execução que lê as mesmas coisas
  não toca em nenhuma.
- **Posicionamento.** Trocar um texto fazia o layout percorrer todos os nós duas vezes, uma no
  arredondamento do taffy e outra para posicionar. Agora só o caminho até o nó que mudou é
  visitado.
- **Fontes.** Abrir lia todas as fontes instaladas: 8 ms com o cache de arquivos quente e 82 ms
  frio. Agora só a fonte de interface é lida, em 2,8 ms com o cache quente; as outras entram
  quando um texto pede.

## De onde vem a CPU que sobra

Com 180 ladrilhos, separando a abertura do resto, cada frame custa 750 µs de CPU ao processo do
Aratu (450 em modo usuário, 300 no kernel) e 525 µs ao do AppKit (433 e 90). A diferença está
quase toda no kernel. Um programa Swift mínimo mostra de onde ela vem
(`python3 bench/floor.py`); cada linha faz só o que diz, a 120 Hz, numa janela do mesmo tamanho:

| O que o programa faz por frame | usuário | kernel | total |
| --- | ---: | ---: | ---: |
| nada, só recebe o display link | 83 µs | 50 µs | 133 µs |
| troca a cor de uma `CALayer` | 200 µs | 83 µs | 283 µs |
| um render pass Metal numa textura, sem apresentar | 233 µs | 200 µs | 433 µs |
| o mesmo, e a textura vira `contents` de uma camada | 300 µs | 217 µs | 517 µs |
| o mesmo, apresentado por `CAMetalLayer` | 383 µs | 317 µs | 700 µs |

O `/usr/bin/time` conta em passos de 10 ms, então cada número tem erro de uns 17 µs por frame;
numa execução anterior a última linha deu 667 µs.

Dois fatos saem daí:

1. Apresentar um frame por `CAMetalLayer` custa de 667 a 700 µs de CPU mesmo sem desenhar nada.
   O Aratu inteiro, com signals, layout, texto e dois draw calls, soma 750 µs: de 50 a 83 µs
   acima desse piso.
2. Um app de `CALayer` não envia comandos à GPU; quem desenha por ele é o WindowServer, que já
   ia compor a tela de qualquer jeito. Por isso o AppKit fica abaixo do piso de quem usa Metal.

Enquanto o Aratu enviar um command buffer por frame, ele não ganha em CPU do processo de um app
de camadas nativas numa tela em que pouca coisa muda. O caminho para ganhar está no ADR-0009.

## Ressalvas

- O display link do AppKit e o laço do winit não são o mesmo mecanismo; a cadência do Aratu
  ainda depende do bloqueio em `nextDrawable`.
- O trabalho na thread principal do AppKit é medido até um observador do run loop que roda
  depois do commit do Core Animation, o que inclui o custo de codificar a transação.
- **A barra do Aratu estava com altura zero nesta medição.** A grade não cabe na janela, e o
  flexbox encolhia a barra de 10 pontos até sumir; o AppKit a desenhava. Corrigido depois
  (`fix(ui): keep sizes on overflow`). É um quad a menos entre 183 ou 1.803; não foi medido de
  novo.
- Uma só máquina, na bateria. Falta medir no iPhone.
