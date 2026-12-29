# Streamlabs Desktop / Groups (subações)

Grupos de fontes em uma cena do Streamlabs Desktop. Rodam em uma conexão com o Streamlabs Desktop, e a cena é a ativa quando Cena está vazia.

## Set Random Group Source Visible

- Classe: subação
- Código: 402
- Tipo: Set Random Group Source Visible
- Categoria: Streamlabs Desktop/Groups
- Requisitos: uma conexão com o Streamlabs Desktop

Mostra uma das fontes escondidas do grupo, sorteada.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão | `connectionId` | O ID da conexão com o Streamlabs Desktop. Vazio: a conexão padrão. |
| Cena (vazio: a atual) | `sceneName` | O nome da cena. Vazio: a cena ativa. |
| Grupo | `groupName` | O nome do grupo. As variáveis são preenchidas primeiro. |
| Tela | `display` | 0 Ambos, 1 Horizontal, 2 Vertical. |

### Argumentos

Nenhum valor definido.

### Observações

- Nada acontece quando todas as fontes do grupo já estão à mostra.

## Hide Group's Sources

- Classe: subação
- Código: 403
- Tipo: Hide Group's Sources
- Categoria: Streamlabs Desktop/Groups
- Requisitos: uma conexão com o Streamlabs Desktop

Esconde todas as fontes visíveis de um grupo.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão | `connectionId` | O ID da conexão com o Streamlabs Desktop. Vazio: a conexão padrão. |
| Cena (vazio: a atual) | `sceneName` | O nome da cena. Vazio: a cena ativa. |
| Grupo | `groupName` | O nome do grupo. As variáveis são preenchidas primeiro. |
| Tela | `display` | 0 Ambos, 1 Horizontal, 2 Vertical. |

### Argumentos

Nenhum valor definido.
