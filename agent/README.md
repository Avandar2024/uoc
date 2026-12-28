# Agent task index

For repository rules, read [`../AGENTS.md`](../AGENTS.md). Before editing, inspect the working diff , then select the relevant milestone from [`tasks.yaml`](tasks.yaml). Read only the task contract and design references relevant to the files you will change. These task files do not override `AGENTS.md`.

| Area | Task contract | Main design reference |
|---|---|---|
| Types and capability boundaries | [`TYPE_SYSTEM_TASK.md`](TYPE_SYSTEM_TASK.md) | `docs/TYPE_BOUNDARIES.md` |
| Simulation domain model | [R2–R7](tasks.yaml) | [Simulation rules](../docs/SIMULATION_RULES.md#domain-model-and-migration-plan) |
| Errors | [`ERRORS_TASK.md`](ERRORS_TASK.md) | `docs/ERROR_ARCHITECTURE.md` |
| ECS/runtime bridge | [`ECS_BRIDGE_TASK.md`](ECS_BRIDGE_TASK.md) | `docs/ECS_SIMULATION_BRIDGE.md` |
| Numerical interfaces | [`NUMERICS_TASK.md`](NUMERICS_TASK.md) | `docs/NUMERICAL_ARCHITECTURE.md` |
| Rendering | [`RENDERING_TASK.md`](RENDERING_TASK.md) | `docs/RENDERING_ARCHITECTURE.md` |
| Persistence | [`PERSISTENCE_TASK.md`](PERSISTENCE_TASK.md) | `docs/PERSISTENCE_ARCHITECTURE.md` |
| AI lifecycle | [`AI_BEHAVIOR_TASK.md`](AI_BEHAVIOR_TASK.md) | `docs/AI_BEHAVIOR_SOURCE_MAP.md` |
| AI strategy | [`AI_STRATEGY_TASK.md`](AI_STRATEGY_TASK.md) | `docs/AI_STRATEGY_ARCHITECTURE.md` |

Follow [Simulation rules](../docs/SIMULATION_RULES.md) for gameplay decisions. Legacy paths in `tasks.yaml` provide context. Project fixtures define acceptance unless a task explicitly requires compatibility.
