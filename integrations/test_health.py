import json
import unittest
from datetime import datetime, timedelta, timezone
from unittest.mock import Mock, patch
from urllib.error import URLError

import health


class Readings(unittest.TestCase):
    @patch("health.urlopen", side_effect=URLError("unreachable"))
    def test_failed_check_and_missing_telemetry(self, _):
        now = datetime.now(timezone.utc)
        cloud = Mock()
        cloud.describe_alarms.return_value = {
            "MetricAlarms": [{"AlarmName": "errors", "StateValue": "ALARM"}]
        }
        cloud.get_metric_statistics.side_effect = [
            {"Datapoints": [
                {"Timestamp": now, "Average": 15, "Unit": "Count"},
                {"Timestamp": now - timedelta(minutes=1), "Average": 2},
            ]},
            {"Datapoints": []},
        ]
        result = health.collect({
            "repo": "example/app",
            "health_url": "https://app.example.com/health",
            "alarms": ["errors", "gone"],
            "metrics": [
                {"namespace": "App", "name": name, "dimensions": {}}
                for name in ("errors", "missing")
            ],
        }, cloud, now)
        self.assertFalse(result["check"])
        self.assertEqual([a["state"] for a in result["alarms"]], ["ALARM", "UNKNOWN"])
        self.assertEqual([m["value"] for m in result["metrics"]], [15, None])
        self.assertEqual(json.loads(json.dumps(result))["observed"], int(now.timestamp()))
