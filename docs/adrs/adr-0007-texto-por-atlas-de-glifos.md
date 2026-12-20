# ADR-0007: Texto por Atlas de Glifos, com Shaping do cosmic-text

**Status:** Aprovado
**Data:** 2026-12-19
**Versão:** 1.0

---

## Contexto

**Problema Identificado:**
Texto é a maior parte de quase toda tela. No UIKit e no Android cada rótulo é rasterizado na
CPU para um bitmap próprio. O Aratu precisa de texto que siga as mesmas regras do resto: uma
instância por glifo, um draw call por camada, envio só do que mudou.

**Requisitos:**

- Um glifo é rasterizado uma vez, não uma vez por rótulo
- Mover um rótulo não refaz nada
- Os dois backends produzem os mesmos pixels

---

## Decisão

- **Shaping e quebra de linha: cosmic-text 0.19** (`aratu-text`). Rasterização pelo swash, que
  vem junto.
- **Atlas de cobertura na cena:** uma textura de um byte por texel (`Atlas`, 1024 x 1024),
  com alocação em prateleiras e um texel de folga entre vizinhos. A GPU recebe só o retângulo
  que mudou.
- **Glifo é instância:** o segundo `Store` de cada camada guarda retângulo de destino e
  retângulo de origem no atlas. Um draw call a mais por camada que tem texto.
- **Rasterização no tamanho do aparelho:** o glifo é gerado em `tamanho x escala` pixels e
  desenhado um para um, com amostragem linear.
- **O rótulo guarda o parágrafo formado** (`Paragraph`), para medir e emitir sem formar de novo.

Medido no `tiles --auto` (MacBook M4, `--release`, um rótulo e oito ladrilhos mudando por
frame, 118 fps):

| Etapa `update` por frame              | Valor  |
| ------------------------------------- | ------ |
| Formando o texto duas vezes por mudança | 281 µs |
| Guardando o parágrafo por rótulo        | 198 µs |

O primeiro frame enviava o atlas inteiro (1.055.008 bytes); enviando só as prateleiras em uso,
passou a 38.176.

---

## Alternativas Consideradas

- **CoreText no iOS e o equivalente no Android.** Dá a fonte do sistema e o desenho exato da
  plataforma, emoji incluído. Rejeitada por agora: são duas implementações, e a comparação
  entre backends deixaria de ser pixel a pixel. Pode voltar como fonte de glifos atrás da
  mesma interface.
- **parley com swash.** Mais modular e mais leve que o cosmic-text. Preterida por
  familiaridade, não por medição; vale comparar quando o texto entrar em benchmark.
- **SDF de glifos**, que escala sem rasterizar de novo. Perde nitidez em corpo pequeno, que é
  o caso comum de UI, e não é preciso: o tamanho em pixels é conhecido.
- **Um bitmap por rótulo.** É o que as plataformas fazem e o que queremos evitar.

---

## Consequências

**Positivas:**

- Texto repetido custa memória uma vez; mover um rótulo é mudar posições de instâncias
- Os mesmos testes de conformidade cobrem Metal e wgpu

**Negativas:**

- **`FontSystem::new()` varre as fontes do sistema na abertura.** Medido com o disco quente:
  `tiles` chega ao primeiro frame em 114 ms, contra 101 ms do `rects` sem texto e 114 ms do
  app de CALayers (mediana de 5 execuções). Falta medir a frio e no celular.
- **Sem emoji e sem glifo colorido.** O atlas tem um canal; imagem colorida é descartada.
- **O atlas não cresce nem descarta.** Quando enche, glifo novo não aparece.
- **Todo o texto de uma camada pinta por cima de todos os quads dela.** Um painel que deveria
  cobrir um texto precisa estar em outra camada.
- **Mudar um rótulo ainda custa cerca de 200 µs**, entre shaping e layout.
- **O cosmic-text traz 46 crates** para o binário (`cargo tree -p aratu-text`). Tamanho a
  medir.

---

## Referências

- `crates/aratu-text/`, `crates/aratu-scene/src/atlas.rs`
- `crates/aratu-render/src/conformance.rs` (casos de glifo)
- ADR-0002, ADR-0003
