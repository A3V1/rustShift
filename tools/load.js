import http from "k6/http";
import { check } from "k6";
import exec from "k6/execution";
import { SharedArray } from "k6/data";
import { b64decode } from "k6/encoding";

const cases = new SharedArray("requests", () =>
  open(__ENV.CORPUS || "../corpus.jsonl").trim().split("\n").map((line) => JSON.parse(line))
);

export const options = {
  thresholds: {
    checks: ["rate==1"],
    iterations: [`count==${cases.length}`],
  },
  scenarios: {
    corpus: {
      executor: "shared-iterations",
      vus: Number(__ENV.VUS || 8),
      iterations: cases.length,
      maxDuration: "10m",
    },
  },
};

export default function () {
  const request = cases[exec.scenario.iterationInTest];
  const origin = (__ENV.ORIGIN || "http://127.0.0.1:8000").replace(/\/$/, "");
  const body = request.body_base64 === undefined ? request.body ?? null : b64decode(request.body_base64);
  const response = http.request(request.method, origin + request.path, body, {
    headers: request.headers || {},
    redirects: 0,
    responseCallback: http.expectedStatuses({ min: 200, max: 499 }),
  });
  check(response, { "received an HTTP response": (result) => result.status !== 0 });
}
