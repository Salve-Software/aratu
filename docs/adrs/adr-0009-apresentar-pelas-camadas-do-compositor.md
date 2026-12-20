# ADR-0009: Apresentar pelas Camadas do Compositor do Sistema

**Status:** Proposto
**Data:** 2026-12-20
**Versão:** 1.0

---

## Contexto

**Situação Atual:**
O backend Metal (ADR-0005) desenha a tela inteira num `CAMetalLayer`. Todo frame em que
qualquer coisa muda envia um command buffer à GPU e apresenta um drawable.

**Problema Identificado:**
No cenário `tiles` com 180 ladrilhos (`docs/benchmarks/2026-12-19-macos-tiles.md`, MacBook M4,
macOS 26.6.2, 120 Hz, `--release`), o Aratu trabalha menos que o AppKit na thread principal
(245 contra 400 µs por frame) e mesmo assim gasta mais CPU no processo:

| CPU do processo por frame | usuário | kernel | total  |
| ------------------------- | ------: | -----: | -----: |
| aratu (Metal)             | 450 µs  | 300 µs | 750 µs |
| appkit-tiles (CALayers)   | 433 µs  | 90 µs  | 525 µs |

Um programa Swift mínimo (`python3 bench/floor.py`) mostra que a diferença é o preço de
apresentar por Metal, não o que o Aratu faz antes:

| O que o programa faz por frame                       | total  |
| ---------------------------------------------------- | -----: |
| nada, só recebe o display link                       | 133 µs |
| troca a cor de uma `CALayer`                         | 283 µs |
| um render pass Metal numa textura, sem apresentar    | 433 µs |
| o mesmo, e a textura vira `contents` de uma camada   | 517 µs |
| o mesmo, apresentado por `CAMetalLayer`              | 700 µs |

O Aratu inteiro está 50 µs acima da última linha. Não há o que enxugar no framework que leve
de 750 a menos de 525: enviar um command buffer já custa 300 µs sobre o display link, e
apresentá-lo pelo `CAMetalLayer` mais 267. Um app de `CALayer` não paga nenhum dos dois, porque
quem desenha por ele é o WindowServer.

**Requisitos:**

- CPU do processo menor que a do `appkit-tiles` no `tiles` com 180 ladrilhos
- Rolagem e animação de transformação sem enviar comando à GPU a cada frame
- Manter o que já se ganha: trabalho na thread principal e cenas de 10 mil e 100 mil quads
- Os testes de conformidade continuam valendo para o que é desenhado na GPU

---

## Decisão

Proposta, em três passos. Cada um só começa depois de medir o anterior com `bench/run.py`.

1. **Apresentar por `IOSurface` como `contents` de uma `CALayer`**, no lugar do
   `CAMetalLayer`. O Aratu desenha numa textura criada sobre a superfície, espera o command
   buffer ser agendado (`waitUntilScheduled`) e troca o `contents` dentro de uma
   `CATransaction`. Três superfícies, escolhendo uma que o compositor não esteja usando
   (`IOSurfaceIsInUse`). O piso medido cai de 700 para 517 µs.
2. **Uma camada do sistema por camada da cena.** Cada `Layer` do `aratu-scene` vira uma
   `CALayer` com a sua superfície, redesenhada só quando o conteúdo dela muda. Deslocamento,
   escala e opacidade viram propriedade da `CALayer`: rolar passa a custar o que custa trocar
   uma propriedade (283 µs no piso), sem render pass.
3. **Mudança pequena sem GPU.** Um quad sozinho que muda todo frame, como um ladrilho que
   troca de cor, é promovido a `CALayer` própria com cor e raio. Só entra se os dois primeiros
   passos não bastarem.

Nenhum passo foi implementado. Os números do piso são de um programa mínimo, não do Aratu, e
o ganho de cada passo é hipótese até ser medido no `tiles` e no `rects`.

---

## Alternativas Consideradas

- **Continuar no `CAMetalLayer` e reduzir o custo de codificar.** O Aratu está 50 µs acima do
  piso de 700 µs; zerar essa diferença ainda deixa 175 µs atrás do AppKit.
- **Backend só de `CALayer`, uma por quad.** É o braço `appkit-layers`: com 100 mil quads em
  movimento ele leva 7.470 µs por frame na thread principal, contra 147 µs do Aratu. Serve
  para os poucos elementos promovidos do passo 3, não para a cena.
- **Rasterizar na CPU as regiões que mudam**, direto na superfície. Não envia comando à GPU,
  mas são dois rasterizadores que precisam dar o mesmo pixel. Fica como recurso se o passo 3
  não cobrir texto que muda todo frame.
- **Aceitar a diferença.** Rejeitada: tela em que pouca coisa muda por frame é o caso comum de
  app, e é onde hoje perdemos.

---

## Consequências

**Positivas:**

- A CPU de um frame pequeno passa a depender de quantas camadas mudaram, não de haver frame
- Rolagem pelo compositor, que já estava no roteiro, sai do mesmo mecanismo
- Camada que não muda não é redesenhada nem reenviada

**Negativas:**

- **Mais código `unsafe` e mais API de plataforma** (`IOSurface`, `CATransaction`) no
  `aratu-metal`. Mitigação: continua sendo o único crate com `unsafe`.
- **O contrato de backend (ADR-0008) cresce**: apresentar deixa de ser "um alvo por janela".
  O wgpu continuaria apresentando a tela inteira.
- **Memória.** Três superfícies de 864 x 1800 somam 18,7 MB, contra 12,4 MB de dois drawables;
  uma superfície por camada da cena multiplica isso. Sem mitigação definida.
- **Conteúdo e transformação podem chegar em frames diferentes** se não forem commitados
  juntos, e duas camadas podem rasgar entre si. Mitigação: uma `CATransaction` por frame,
  depois do `waitUntilScheduled`.
- **Os testes de pixel não veem a composição do sistema.** O que a `CALayer` faz com a
  superfície só aparece em captura de tela.
- **Android precisa de desenho próprio** (`SurfaceControl`). Lá o nativo também envia à GPU a
  cada frame que muda, então a desvantagem pode nem existir; falta medir.

---

## Referências

- `docs/benchmarks/2026-12-19-macos-tiles.md`, `bench/floor.py`, `bench/macos/present-floor/`
- ADR-0005, ADR-0008
- Camadas nativas do Firefox no macOS (Core Animation com `IOSurface`), que partiram do mesmo
  problema
