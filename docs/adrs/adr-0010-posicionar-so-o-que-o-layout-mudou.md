# ADR-0010: Posicionar Só o que o Layout Mudou

**Status:** Aprovado
**Data:** 2026-12-20
**Versão:** 1.0

---

## Contexto

**Situação Atual:**
O `aratu-ui` usa o taffy para o flexbox (ADR-0006 cuida de quem pede layout; aqui é o que
acontece depois). O taffy já refaz só os nós sujos e os ancestrais deles.

**Problema Identificado:**
Depois de cada layout, duas passadas percorriam a árvore inteira:

- o arredondamento do taffy (`round_layout`), que desce por todos os nós a cada
  `compute_layout`
- o `place` do `aratu-ui`, que lia o layout de cada nó e escrevia o retângulo na cena

No `tiles` (`docs/benchmarks/2026-12-19-macos-tiles.md`), trocar o texto do contador custava
proporcional ao número de ladrilhos, que não tinham nada a ver com a mudança.

**Requisitos:**

- Mudar um nó visita esse nó, os ancestrais e o que de fato se moveu
- Bordas no pixel físico, sem fresta entre vizinhos
- Nenhuma dependência de detalhe interno do taffy

---

## Decisão

- **Os nós ficam em pré-ordem**, e cada um guarda onde a sua subárvore acaba
  (`subtree_ends`). Pular uma subárvore é pular um trecho contínuo das colunas.
- **Quem muda o layout marca o caminho até a raiz** (`touched`). É o mesmo caminho que o taffy
  suja.
- **`place` pula a subárvore de um nó** quando as quatro condições valem: o nó não está
  marcado, a caixa dele não mudou, o pai não mudou de tamanho e a escala é a mesma. A última
  condição do pai existe porque medidas em porcentagem do filho dependem do tamanho do pai.
- **O arredondamento do taffy fica desligado** (`disable_rounding`). O `place` arredonda as
  bordas da caixa acumulada, só dos nós que visita, para o pixel físico (`snap`): meio ponto é
  um pixel em tela 2x.

Medido no `tiles` (MacBook M4, `--release`, trabalho na thread principal por frame, p50):

| Ladrilhos | antes    | depois   |
| --------- | -------: | -------: |
| 180       | 373 µs   | 315 µs   |
| 1.800     | 1.801 µs | 1.508 µs |

O resto do custo com 1.800 ladrilhos era dos signals, corrigido à parte (ADR-0006, versão 1.1).

Travado por `a_text_change_revisits_only_the_path_down_to_its_label` (504 nós montados, 3
visitados numa troca de texto) e `edges_land_on_device_pixels`.

---

## Alternativas Consideradas

- **Comparar o layout de todos os nós e escrever só os diferentes.** A cena já ignora
  retângulo igual; o custo era a visita, não a escrita.
- **Perguntar ao taffy quais nós ganharam layout novo.** A versão 0.17 não expõe isso.
- **Deixar o arredondamento do taffy e pular só o `place`.** Sobrava uma passada inteira por
  layout, e o arredondamento era para o ponto, não para o pixel.

---

## Consequências

**Positivas:**

- O custo de reposicionar segue o que se moveu
- Borda nítida em tela 2x e 3x para medidas fracionárias em pontos

**Negativas:**

- **A regra de pular depende do que o layout usa.** Ela vale para o flexbox com medidas em
  pontos e porcentagem do pai. Propriedade nova cujo resultado dependa de outra coisa (o
  tamanho da janela, por exemplo) precisa marcar os nós afetados, ou eles ficam com a caixa
  velha sem erro nenhum.
- **Mover um nó ainda visita todos os descendentes dele**, porque a cena guarda posição
  absoluta. Some quando o conteúdo que se move junto virar camada com deslocamento próprio.
- **A posição agora pode ser meio ponto**, onde antes era sempre inteira. Quem comparar
  retângulos em teste precisa contar com a escala.

---

## Referências

- `crates/aratu-ui/src/host.rs`
- `docs/benchmarks/2026-12-19-macos-tiles.md`
- ADR-0002, ADR-0006
