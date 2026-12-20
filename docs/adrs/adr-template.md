# ADR-[NÚMERO]: [Título Descritivo da Decisão]

> **📝 Instruções:**
>
> - **Número:** Use sequência incremental de 4 dígitos (0001, 0002, 0003...)
> - **Arquivo:** `adr-NNNN-slug-em-kebab.md`, em `docs/adrs/`
> - **Título:** Seja claro e específico sobre qual decisão está sendo documentada
> - **Formato:** Use verbos no presente ou substantivos (ex: "Uso de Redis Pub/Sub", "Escolha do Banco de Dados NoSQL")
>
> **Exemplos de títulos:**
>
> - "Adoção de Kubernetes para Orquestração de Containers"
> - "Uso de Event Sourcing para Auditoria"
> - "Migração de Monolito para Microserviços"

**Status:** [Proposto | Aprovado | Substituído por ADR-NNNN | Descontinuado]
**Data:** [AAAA-MM-DD]
**Versão:** 1.0

---

## Contexto

> **📝 Instruções:** Descreva o cenário, problema ou necessidade que motivou esta decisão arquitetural. Explique:
>
> - **Qual é o problema atual?** (situação existente, dificuldades, limitações)
> - **Por que isso é importante?** (impacto no negócio, usuários, equipe)
> - **Quais são os requisitos/restrições?** (técnicos, de negócio, regulatórios)
> - **Qual o contexto técnico e de negócio?** (sistema atual, integrações, volume)
>
> **Dica:** Seja factual e objetivo. Forneça dados quantitativos quando possível (ex: volume de requisições, tempo de resposta atual, número de usuários).

### Estrutura sugerida:

**Situação Atual:**  
[Descrever o estado atual do sistema/processo e suas limitações]

**Problema Identificado:**  
[Explicar claramente qual problema precisa ser resolvido]

**Impacto:**  
[Detalhar como este problema afeta usuários, negócio ou operações]

**Requisitos:**

- [Requisito 1: ex: Deve suportar X requisições/segundo]
- [Requisito 2: ex: Latência máxima de Y milissegundos]
- [Requisito 3: ex: Deve ser compatível com infraestrutura existente]

**Restrições:**

- [Restrição 1: ex: Orçamento limitado]
- [Restrição 2: ex: Tempo de implementação < 3 meses]
- [Restrição 3: ex: Deve usar stack tecnológica já adotada]

**Contexto Técnico:**  
[Informações sobre arquitetura atual, integrações, dependências]

---

## Decisão

> **📝 Instruções:** Descreva claramente qual decisão foi tomada. Seja específico e direto.
>
> - **O QUE** será feito (tecnologia, padrão, abordagem escolhida)
> - **COMO** será implementado (visão de alto nível)
> - **ONDE** será aplicado (escopo - todo sistema, módulo específico, etc.)
> - **QUANDO** será implementado (agora, gradualmente, futuramente)

### Estrutura sugerida:

**Decisão Principal:**  
[Descrever a decisão tomada de forma clara e direta. Ex: "Adotaremos Redis Pub/Sub como mecanismo de mensageria para comunicação assíncrona entre serviços"]

**Justificativa Técnica:**  
[Explicar por que esta é a melhor escolha técnica considerando o contexto]

**Escopo de Aplicação:**  
[Definir onde e como esta decisão será aplicada]

- **Abrangência:** [Sistema completo | Módulo X | Novo desenvolvimento]
- **Timeline:** [Imediato | Gradual | Próxima versão]
- **Exceções:** [Casos onde esta decisão NÃO se aplica]

**Detalhes de Implementação (opcional):**

- [Detalhe 1: ex: Configuração de cluster Redis]
- [Detalhe 2: ex: Padrão de naming para canais/tópicos]
- [Detalhe 3: ex: Estratégia de retry e error handling]

**Responsáveis:**  
[Time ou pessoas responsáveis pela implementação]
Exemplo: Squad de Vendas Transacionais + Squad de Infraestrutura

---

## Alternativas Consideradas

> **📝 O que mais foi avaliado:** Liste outras opções e por que foram descartadas.

1. **[Alternativa 1]**: [Por que foi rejeitada]
2. **[Alternativa 2]**: [Por que foi rejeitada]
3. **[Alternativa 3]**: [Por que foi rejeitada]

### Comparação de Alternativas

> **📝 Dica:** Use tabela comparativa quando avaliar múltiplas opções

| Critério                  | [Decisão Escolhida]  | [Alternativa 1]      | [Alternativa 2]      | [Alternativa 3]      |
| ------------------------- | -------------------- | -------------------- | -------------------- | -------------------- |
| **Complexidade**          | [Baixa/Média/Alta]   | [Baixa/Média/Alta]   | [Baixa/Média/Alta]   | [Baixa/Média/Alta]   |
| **Custo**                 | [Baixo/Médio/Alto]   | [Baixo/Médio/Alto]   | [Baixo/Médio/Alto]   | [Baixo/Médio/Alto]   |
| **Performance**           | [Ruim/Boa/Excelente] | [Ruim/Boa/Excelente] | [Ruim/Boa/Excelente] | [Ruim/Boa/Excelente] |
| **Maturidade**            | [Baixa/Média/Alta]   | [Baixa/Média/Alta]   | [Baixa/Média/Alta]   | [Baixa/Média/Alta]   |
| **Time to Market**        | [Longo/Médio/Rápido] | [Longo/Médio/Rápido] | [Longo/Médio/Rápido] | [Longo/Médio/Rápido] |
| **Escalabilidade**        | [Baixa/Média/Alta]   | [Baixa/Média/Alta]   | [Baixa/Média/Alta]   | [Baixa/Média/Alta]   |
| **Suporte da Comunidade** | [Baixo/Médio/Alto]   | [Baixo/Médio/Alto]   | [Baixo/Médio/Alto]   | [Baixo/Médio/Alto]   |
| **Fit com Stack Atual**   | [Ruim/Bom/Excelente] | [Ruim/Bom/Excelente] | [Ruim/Bom/Excelente] | [Ruim/Bom/Excelente] |

---

## Consequências

> **📝 Instruções:** Liste os impactos dessa decisão. Seja honesto e realista sobre prós e contras.
>
> - Consequências **positivas** (benefícios, melhorias esperadas)
> - Consequências **negativas** (trade-offs, limitações, riscos)
> - Consequências **neutras** (mudanças que não são boas nem ruins)
>
> **Importante:** Toda decisão tem trade-offs. Documentar os negativos mostra maturidade arquitetural.

### Positivas ✅

> **📝 Dica:** Seja específico sobre os benefícios. Use métricas quando possível.

- **[Benefício 1]**: [Descrição do impacto positivo]
  - _Exemplo: Redução de 40% no tempo de resposta da API_

- **[Benefício 2]**: [Descrição do impacto positivo]
  - _Exemplo: Simplificação da arquitetura, removendo 3 componentes intermediários_

- **[Benefício 3]**: [Descrição do impacto positivo]
  - _Exemplo: Redução de custo operacional em USD 500/mês_

- **[Benefício 4]**: [Descrição do impacto positivo]
  - _Exemplo: Melhora a experiência do usuário eliminando timeouts_

- **[Benefício 5]**: [Descrição do impacto positivo]
  - _Exemplo: Facilita onboarding de novos desenvolvedores (tecnologia conhecida)_

---

### Negativas ⚠️

> **📝 Dica:** Seja transparente sobre limitações e riscos. Identifique planos de mitigação quando possível.

- **[Trade-off 1]**: [Descrição do impacto negativo]
  - _Exemplo: Mensagens podem ser perdidas em caso de falha (sem garantia de entrega)_
  - **Mitigação:** [Como minimizar este impacto, se possível]

- **[Trade-off 2]**: [Descrição do impacto negativo]
  - _Exemplo: Não há histórico ou replay de eventos_
  - **Mitigação:** [Estratégia para lidar com esta limitação]

- **[Trade-off 3]**: [Descrição do impacto negativo]
  - _Exemplo: Acoplamento temporal entre publisher e subscriber_
  - **Mitigação:** [Como minimizar ou aceitar este risco]

- **[Trade-off 4]**: [Descrição do impacto negativo]
  - _Exemplo: Aumenta a superfície de monitoramento (mais um serviço para observar)_
  - **Mitigação:** [Implementação de dashboards e alertas dedicados]

- **[Trade-off 5]**: [Descrição do impacto negativo]
  - _Exemplo: Dependência de infraestrutura adicional (Redis cluster)_
  - **Mitigação:** [Setup de HA e backup strategies]

---

### Neutras ℹ️

> **📝 Instruções:** Liste mudanças que são simplesmente diferentes, sem serem melhores ou piores, mas que tem um impacto direto na forma como os serviços serão implementados

- [Mudança 1: ex: Necessidade de aprender nova ferramenta/tecnologia]
- [Mudança 2: ex: Alteração no processo de deploy]
- [Mudança 3: ex: Mudança na estrutura de dados/schemas]
- [Mudança 4: ex: Necessidade de autenticação adicional entre serviços]

---

## Referências

- [Link 1]
- [Link 2]
