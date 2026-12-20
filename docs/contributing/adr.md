# ADRs — Architecture Decision Records

Decisões arquiteturais do Aratu são registradas em `docs/adrs/`, em português, seguindo
`docs/adrs/adr-template.md`.

## Quando escrever uma ADR

Escreva quando a decisão **sobrevive à tarefa** e um dev futuro perguntaria "por que assim?":

- Escolha entre bibliotecas ou abordagens com trade-off real
- Técnica de desempenho que deixa o código menos óbvio
- Convenção estrutural do projeto (onde mora o quê)
- Hipótese de desempenho que foi medida e descartada
- Reversão de uma decisão anterior

Não escreva para tarefa executada sem bifurcação. ADR registra **decisão**, não changelog.

## Formato

- Arquivo: `docs/adrs/adr-NNNN-slug-em-kebab.md`, numeração incremental de 4 dígitos.
- Seções: Contexto, Decisão, Alternativas Consideradas, Consequências, Referências.
- Copie a estrutura do template, mas **remova os blocos de instrução** (`> 📝 ...`) e os
  exemplos entre colchetes.

## Como escrever

**Seja concreto.** A ADR vale pelo que ela preserva de específico:

- Números medidos, não adjetivos — "mover um quad envia 1.024 bytes", não "envia pouco"
- Aparelho, build e comando de cada número
- Versões exatas quando o comportamento depende delas

**Registre o que foi rejeitado e por quê.** É a parte mais consultada: impede que alguém
refaça o caminho já descartado. Otimização que não rendeu também é decisão.

**Consequências negativas são obrigatórias.** Toda decisão tem custo. Inclua mitigação quando
existir — e quando não existir, diga também.

**Status.** Nasce `Aprovado` (ou `Proposto`, se ainda em discussão). Quando uma decisão for
substituída, marque a antiga como `Substituído por ADR-NNNN` em vez de apagá-la.

## Referência cruzada

ADRs relacionadas se citam na seção Referências. As regras em `docs/contributing/` citam o número
da ADR que as originou.
