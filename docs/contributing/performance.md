# Desempenho

Desempenho é o critério de toda decisão do Aratu. Quando duas opções empatam em tudo menos
nisso, ganha a mais rápida; quando a mais rápida custa clareza, ela ganha do mesmo jeito e a
ADR explica.

## Nenhuma afirmação sem medição

"Mais rápido", "ganha do nativo" e "sem custo" só existem com número. Todo número publicado
tem aparelho, sistema, build, data e comando, e mora em `docs/benchmarks/`.

- **Perfil `ship`** (`cargo build --profile ship`) para todo número publicado.
- **Aparelho físico** para número de celular. Simulador e Mac servem de sinal, e o texto diz
  que é sinal.
- **O braço nativo é o melhor nativo possível.** Reuso de célula, Baseline Profile, R8, release.
  Ganhar de nativo mal escrito não convence ninguém.
- **Publique onde perdemos.** Tabela só com vitória é propaganda.
- **Ordem direta e inversa**, e o mesmo medidor externo para todos os braços.
- **Otimização precisa de antes e depois**, no mesmo cenário. Sem os dois números, é palpite.
- **Todo cenário roda num tamanho pequeno e num dez vezes maior.** Custo que cresce com o
  tamanho da tela, e não com o da mudança, só aparece no maior.
- **CPU do processo se separa em abertura e por frame**, rodando 2 frames e depois 602. A CPU
  por frame tem piso da plataforma (`bench/floor.py`); compare com ele antes de otimizar.

## Regras do caminho quente

- **O custo de um frame segue o tamanho da mudança, não o da cena.** Mexer em um quad não pode
  reenviar a coluna. Trave com teste que conta bytes (`tests.md`).
- **Tela parada, zero trabalho.** Nenhum frame é desenhado sem mudança na cena ou pedido do app.
- **Sem alocação por frame.** Nada de `Vec::new()`, `format!` ou `Box` dentro de `sync`,
  `render` ou do laço de eventos em regime.
- **Sem objeto por elemento.** Elemento é um índice em colunas. Nada de `Box<dyn Trait>`,
  `Rc` ou `Arc` por nó.
- **Um draw call por camada.** Estado de GPU muda entre camadas, nunca entre quads.
- **Shader pronto antes do primeiro frame.** Pipeline nunca é criado durante um frame.
- **Mover muitos de uma vez é uniform.** Scroll, pan e transformação de grupo mexem no offset
  da camada, não em cada rect.

## Antes de otimizar

1. Meça no cenário de benchmark, não num micro-teste inventado.
2. Ache a etapa que domina (`update`, `upload`, `encode`, `present` no relatório do shell).
3. Mude uma coisa. Meça de novo. Registre os dois números no commit ou na ADR.
