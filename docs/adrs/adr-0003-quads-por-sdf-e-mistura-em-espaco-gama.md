# ADR-0003: Quads por SDF, um Draw Call por Camada, Mistura em Espaço Gama

**Status:** Aprovado
**Data:** 2026-12-19
**Versão:** 1.0

---

## Contexto

**Problema Identificado:**
Quase tudo numa tela de app é retângulo: fundo, cartão, botão, borda, divisor. Desenhar cada
um com geometria própria, textura ou troca de estado de GPU multiplica draw calls, e draw call
é o que mais custa na CPU.

**Requisitos:**

- Uma camada inteira num draw call só
- Canto arredondado, borda e antialiasing sem textura e sem MSAA
- Cor igual à que o designer vê no resto do sistema

---

## Decisão

- **Instância de quatro vértices.** Cada quad é uma instância de um triângulo em tira; o
  vertex shader posiciona a partir do rect da instância.
- **SDF no fragment shader.** A distância com sinal até uma caixa arredondada dá a forma, a
  borda e o antialiasing de um pixel de aparelho. O quad cresce um pixel para caber a franja.
- **Um draw call por camada**, com alfa pré-multiplicado e sem depth buffer.
- **Mistura em espaço gama.** O alvo de desenho é um formato sem sufixo sRGB (`Bgra8Unorm` na
  janela, `Rgba8Unorm` no offscreen), e as cores sRGB passam sem conversão.

É a técnica do GPUI, do editor Zed, adaptada para buffers persistentes (ADR-0002).

---

## Alternativas Consideradas

- **Tesselar os cantos.** Mais vértices por quad e antialiasing dependente de MSAA, que custa
  memória e banda em GPU de celular.
- **Textura de nove fatias.** Uma textura por combinação de raio e borda, e troca de textura
  quebra o lote.
- **Mistura linear, com alvo sRGB.** É a fisicamente correta, mas UIKit, Android e navegadores
  misturam em espaço gama. Um translúcido sobre branco sairia diferente do mesmo valor num app
  nativo, e texto ficaria mais fino. Preterida por fidelidade ao sistema, não por custo.

---

## Consequências

**Positivas:**

- 100 mil quads em 1 draw call; a tela de exemplo inteira em 2
- Nenhuma textura e nenhum shader extra por variação de forma

**Negativas:**

- **Um raio só por quad, e sem sombra.** Raio por canto e sombra por SDF entram com a árvore
  de nós; cabem na mesma instância com mais atributos.
- **Translúcido sobre translúcido não é fisicamente correto**, como nas plataformas. Aceito.
- **Sem depth buffer, a ordem de pintura é a ordem das instâncias** (ADR-0002).
- **Todo fragmento paga o SDF**, inclusive o miolo de um retângulo grande. Se o perfil mostrar
  que a GPU é o gargalo, o miolo pode virar um quad opaco sem SDF.

---

## Referências

- `crates/aratu-render/src/quad.wgsl`, `crates/aratu-render/src/quads.rs`
- `crates/aratu-render/src/surface.rs` (escolha do formato)
- ADR-0002
