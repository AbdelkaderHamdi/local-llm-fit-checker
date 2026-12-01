import type { Recommendation } from "../types";

const GIB = 1024 ** 3;

const formatGB = (bytes: number) => `${(bytes / GIB).toFixed(1)} GB`;

export default function ModelCard({ model, estimate }: Recommendation) {
  const isMoe = (model.expert_count ?? 0) > 1;

  return (
    <article className="hardware-card model-card">
      <div className="card-heading">
        <span className="card-icon">{estimate.device === "Cpu" ? "CPU" : "GPU"}</span>
        <span className="card-label">RUNS WELL</span>
      </div>

      <h2>{model.model_name}</h2>
      <p className="subtitle">
        {model.quantization}
        {isMoe ? ` · MoE ${model.expert_used_count}/${model.expert_count} experts` : ""}
      </p>

      <div className="spec-row">
        <span>Estimated speed</span>
        <strong>{estimate.tokens_per_second.toFixed(1)} tokens/s</strong>
      </div>

      <div className="spec-row">
        <span>Memory needed</span>
        <strong>{formatGB(estimate.memory_bytes)}</strong>
      </div>

      <div className="spec-row">
        <span>File size</span>
        <strong>{formatGB(model.file_size_bytes)}</strong>
      </div>
    </article>
  );
}
