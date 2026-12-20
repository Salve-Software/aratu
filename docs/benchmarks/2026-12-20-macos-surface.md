# Apresentar sem `CAMetalLayer` no macOS

**Data:** 2026-12-20. **Dados brutos:** `bench/results/2026-12-20-0900-tiles/`,
`2026-12-20-0917-rects/` (`churn`) e `2026-12-20-0922-rects/` (`pan`).

O relatório de 2026-12-19 mostrou que o Aratu perdia em CPU do processo, em tela pequena, por
causa do preço de apresentar por `CAMetalLayer`. Este mede as ideias para sair desse piso
(ADR-0009), uma de cada vez, e depois as duas suítes com o que ficou.

Continua sendo sinal, não veredito: um Mac, com a máquina em uso durante as medições. O
notebook agora está na tomada; os números não se comparam diretamente com os de ontem, na
bateria.

## Condições

- **date:** 2026-12-20 09:00 -0300
- **machine:** Apple M4
- **model:** Mac16,1
- **os:** macOS 26.6.2
- **power:** AC Power
- **rustc:** rustc 1.95.0 (59807616e 2026-04-14)
- **swiftc:** Apple Swift version 6.4 (swiftlang-6.4.0.34.1 clang-2100.3.34.1)
- **tela:** 120 Hz; janela de 432 x 900 pontos no `tiles` e de 1200 x 800 no `rects`
- **comandos:** `python3 bench/floor.py`, `python3 bench/ab.py ...`,
  `python3 bench/run.py --suite tiles --reps 3`, `--suite rects --scenarios pan --reps 3` e
  `--suite rects --scenarios churn`

## O piso de cada jeito de apresentar

Programa Swift mínimo (`bench/macos/present-floor`), 600 frames, mediana de 3 execuções
intercaladas, CPU do processo por frame lida do `wait4`:

| O que o programa faz por frame | usuário | kernel | total |
| --- | ---: | ---: | ---: |
| nada, só recebe o display link | 77 µs | 29 µs | 106 µs |
| troca a cor de uma CALayer | 181 µs | 62 µs | 243 µs |
| troca a cor de nove CALayers | 220 µs | 71 µs | 291 µs |
| escreve 44 x 44 pixels numa superfície e a põe como contents | 160 µs | 90 µs | 249 µs |
| um render pass Metal numa superfície, sem apresentar | 217 µs | 253 µs | 470 µs |
| o mesmo, com command buffer sem retenção | 189 µs | 217 µs | 406 µs |
| render pass e contents, sem esperar a GPU | 261 µs | 239 µs | 500 µs |
| render pass, e contents quando a GPU agenda | 267 µs | 239 µs | 506 µs |
| render pass, espera a GPU agendar, contents | 276 µs | 244 µs | 520 µs |
| render pass apresentado por CAMetalLayer | 345 µs | 353 µs | 698 µs |
| o mesmo, dirigido por CAMetalDisplayLink | 313 µs | 351 µs | 664 µs |

Três coisas saem daí. Trocar o `CAMetalLayer` por uma superfície como `contents` tira uns
180 µs (698 para 520). Um render pass vazio custa uns 260 µs a mais que escrever os pixels
pela CPU (506 a 520 contra 249). E pôr pixels na superfície pela CPU, sem GPU nenhuma, custa
menos que trocar nove camadas nativas (249 contra 291).

## Cada ideia, medida no Aratu

`tiles` com 180 ladrilhos, 600 frames, mediana de 5 execuções intercaladas (`bench/ab.py`);
entre parênteses, do menor ao maior valor.

**Compasso por display link e apresentação por superfície**

| Medida | laço antigo | display link | superfície | appkit-tiles |
| --- | ---: | ---: | ---: | ---: |
| Intervalo entre frames p99, ms | 8,80 | 8,75 | 8,42 | 8,36 |
| Trabalho na thread principal p50, µs | 248 | 241 | 483 | 404 |
| CPU por frame em modo usuário, µs | 481 | 501 | 412 | 414 |
| CPU por frame no kernel, µs | 391 | 376 | 252 | 80 |
| CPU por frame, µs | 870 (830 a 894) | 869 (860 a 891) | 665 (602 a 716) | 498 (415 a 527) |
| Pico de memória, MB | 89 | 89 | 95 | 17 |

O display link sozinho quase não mexe: a cadência ainda dependia do `nextDrawable`. A
superfície tira 204 µs de CPU por frame e leva a cadência para perto da do AppKit. A CPU em
modo usuário empata com a do AppKit; o que sobra é kernel. Em troca, a thread principal passa
a esperar a GPU agendar o frame antes de entregar a superfície.

**Entregar a superfície fora da thread principal**

| Medida | esperando | no handler | CAMetalLayer | appkit-tiles |
| --- | ---: | ---: | ---: | ---: |
| Trabalho na thread principal p50, µs | 472 | 226 | 243 | 418 |
| Trabalho na thread principal p99, µs | 850 | 402 | 348 | 749 |
| CPU por frame, µs | 638 (598 a 722) | 702 (659 a 740) | 875 (852 a 989) | 517 (471 a 561) |
| Intervalo entre frames p99, ms | 8,46 | 8,46 | 8,93 | 8,37 |

Trocar o `contents` no handler que o Metal chama quando agenda o frame devolve a thread
principal, ao custo de uns 60 µs de CPU, com as faixas se sobrepondo. Ficou.

**Command buffer sem retenção: descartado**

| CPU por frame, µs | com retenção | sem retenção |
| --- | ---: | ---: |
| apresentando por superfície | 688 (651 a 731) | 710 (659 a 743) |
| apresentando por CAMetalLayer | 876 (816 a 959) | 795 (770 a 966) |

A sonda prometia 64 µs. No Aratu o efeito some no ruído, num sentido num caminho e no oposto
no outro, e a técnica exige esperar a GPU antes de trocar qualquer buffer. Não entrou.

**Quantas superfícies.** Três seguram 119 fps no `rects` e no `tiles`. Deixar o conjunto
crescer guardava uma quarta para sempre, depois da rajada de frames da abertura: 15 MB na
janela do `rects`. O limite ficou em três; um frame que não acha superfície livre é tentado
de novo no vsync seguinte.

## As suítes, com a superfície como padrão no macOS

`aratu` apresenta por superfície; `aratu-metal` é o mesmo binário com `--backend metal`
(`CAMetalLayer`).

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

## Leitura

**Contra o `CAMetalLayer`.** A CPU do processo cai nos oito casos, de 0,55-0,64 s para
0,46-0,55 s em 600 frames, e a cadência melhora de 8,9-9,9 ms para 8,4-8,6 ms de p99. O
trabalho na thread principal fica igual na mediana e um pouco acima na cauda (no pior caso,
515 contra 422 µs de p99). A memória sobe o tamanho de uma superfície: 5 a 6 MB na janela do
`tiles`, 12 a 18 MB na do `rects`.

**Contra o AppKit.** O Aratu ganha em trabalho na thread principal nos oito casos e na
abertura em sete (empata no `rects` com 1.000 quads parados, 117 contra 116 ms). Em CPU do
processo ganha em seis dos oito: perde só nas duas telas
pequenas em que quase nada muda, `tiles` com 180 ladrilhos (0,54 contra 0,36 s) e `rects` com
1.000 quads parados (0,49 contra 0,32 s). Com 1.800 ladrilhos passou a ganhar (0,55 contra
0,59 s). A cadência ficou a menos de 0,3 ms da do AppKit nas cenas pequenas e bem à frente
nas grandes. Em memória perde até 10 mil elementos.

**O que ainda falta para as telas pequenas.** A diferença é o envio à GPU, que o AppKit não
faz. A sonda diz que escrever na superfície pela CPU custa 249 µs por frame, contra 500 de
um render pass: rasterizar na CPU o dano pequeno é a próxima experiência.

## Ressalvas

- O Mac estava em uso. O harness repetiu sozinho as execuções em que a taxa
  de quadros despencou (a tela foi a 60 Hz ao menos uma vez), mas perturbação menor passa.
- A suíte `rects` teve 3 repetições no `pan` e 2 no `churn`.
- As cores do caminho de superfície foram conferidas por captura da janela: idênticas às do
  `CAMetalLayer`, depois de marcar as superfícies como sRGB.
- Nada disso foi testado no iOS, que continua no `CAMetalLayer`.
