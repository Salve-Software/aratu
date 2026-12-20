# ADR-0009: Apresentar pelas Camadas do Compositor do Sistema

**Status:** Aprovado no passo 1; passos 2 a 4 propostos
**Data:** 2026-12-20
**Versão:** 1.1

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

Em quatro passos, cada um medido antes do seguinte. O primeiro está feito.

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
4. **Dano pequeno rasterizado na CPU.** Acrescentado depois de medir o passo 1: escrever
   pixels na superfície pela CPU e trocar o `contents` custa 249 µs por frame num programa
   mínimo, contra 506 a 520 µs com um render pass. Um frame que só repinta uns poucos
   retângulos não precisaria da GPU.

Todas essas ideias serão experimentadas e medidas. Os passos 2 a 4 continuam sendo hipótese até
terem número.

### Resultado do passo 1

Implementado em `crates/aratu-metal/src/surface.rs` e padrão no macOS desde 2026-12-20
(`Backend::Surface`; o iOS continua no `CAMetalLayer` até ser testado lá). O compasso dos
frames vem de um display link (`FrameClock`), porque sem `nextDrawable` nada mais espera
pelo vsync. Medições em `docs/benchmarks/2026-12-20-macos-surface.md`; `tiles` com 180
ladrilhos, mediana de 5 execuções intercaladas, MacBook M4 na tomada:

| Medida                              | CAMetalLayer | superfície | appkit-tiles |
| ----------------------------------- | -----------: | ---------: | -----------: |
| CPU do processo por frame           | 875 µs       | 702 µs     | 517 µs       |
| Trabalho na thread principal p50    | 243 µs       | 226 µs     | 418 µs       |
| Intervalo entre frames p99          | 8,93 ms      | 8,46 ms    | 8,37 ms      |
| Pico de memória                     | 89 MB        | 95 MB      | 17 MB        |

Nas duas suítes, a CPU do processo caiu nos oito casos e o Aratu passou a ganhar do AppKit em
seis deles; continua perdendo nas duas telas pequenas em que quase nada muda.

Três detalhes que a implementação precisou acertar:

- **Transação explícita.** O winit desenha depois do observador de commit do Core Animation.
  Com transação implícita o `contents` só ia para o compositor no ciclo seguinte: faltava
  superfície livre e o app caía para 80 fps.
- **Entrega no handler de agendamento.** Esperar a GPU na thread principal
  (`waitUntilScheduled`) custava 250 µs de parede por frame. Trocar o `contents` no handler
  que o Metal chama ao agendar levou o trabalho da thread principal de 472 para 226 µs, por
  uns 60 µs a mais de CPU.
- **Superfícies marcadas como sRGB.** Sem o perfil, o compositor mostra os valores direto no
  espaço da tela (P3) e as cores saem mais saturadas que as do `CAMetalLayer`.

---

## Alternativas Consideradas

- **Command buffer sem retenção** (`commandBufferWithUnretainedReferences`). O programa
  mínimo prometia 64 µs por frame. No Aratu deu 710 contra 688 µs apresentando por superfície
  e 795 contra 876 µs por `CAMetalLayer`, com faixas sobrepostas e sentidos opostos. Como
  obriga a esperar a GPU antes de trocar qualquer buffer, não entrou.
- **Trocar o `contents` sem esperar a GPU.** Mesma CPU das outras duas formas (500 µs no
  programa mínimo). Rejeitada: sob carga o compositor pode ler a superfície antes de o frame
  ser agendado e mostrar a imagem de três frames atrás.
- **`CAMetalDisplayLink`.** 664 contra 698 µs no programa mínimo: melhora pouco e continua
  acima da superfície (506 a 520 µs).
- **Deixar o conjunto de superfícies crescer.** Guardava uma quarta para sempre depois da
  rajada de frames da abertura, 15 MB na janela do `rects`. Três bastam para 119 fps.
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
- **Memória.** Medido: 5 a 6 MB a mais na janela do `tiles` (864 x 1800) e 12 a 18 MB na do
  `rects` (2400 x 1600), o tamanho de uma superfície. Com duas, o frame seguinte acharia a
  anterior ainda em uso pelo compositor. Uma superfície por camada da cena (passo 2)
  multiplica isso. Sem mitigação definida.
- **Um frame sem superfície livre é pulado**, onde o `nextDrawable` esperava. Com o
  compositor atrasado, a cadência cai em degraus de um frame.
- **Sem display link não há compasso.** Em macOS anterior ao 14 o shell volta para o
  `CAMetalLayer`.
- **A thread do Metal mexe numa `CALayer`.** É permitido dentro de transação explícita, mas é
  mais um ponto de concorrência num crate com `unsafe`.
- **Conteúdo e transformação podem chegar em frames diferentes** se não forem commitados
  juntos, e duas camadas podem rasgar entre si. Mitigação: uma `CATransaction` por frame,
  depois do `waitUntilScheduled`.
- **Os testes de pixel não veem a composição do sistema.** O que a `CALayer` faz com a
  superfície só aparece em captura de tela.
- **Android precisa de desenho próprio** (`SurfaceControl`). Lá o nativo também envia à GPU a
  cada frame que muda, então a desvantagem pode nem existir; falta medir.

---

## Referências

- `docs/benchmarks/2026-12-19-macos-tiles.md`, `docs/benchmarks/2026-12-20-macos-surface.md`
- `bench/floor.py`, `bench/ab.py`, `bench/macos/present-floor/`
- ADR-0005, ADR-0008
- Camadas nativas do Firefox no macOS (Core Animation com `IOSurface`), que partiram do mesmo
  problema
