import { useEffect, useState } from "react";

type Status = "checking" | "ready" | "unavailable";

export function App() {
  const [status, setStatus] = useState<Status>("checking");

  useEffect(() => {
    const controller = new AbortController();
    fetch("/readyz", { signal: controller.signal })
      .then((response) => setStatus(response.ok ? "ready" : "unavailable"))
      .catch(() => {
        if (!controller.signal.aborted) setStatus("unavailable");
      });
    return () => controller.abort();
  }, []);

  return (
    <main>
      <h1>Vette</h1>
      <p role="status">API: {status}</p>
    </main>
  );
}
