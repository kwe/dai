"""Scheduled Lambda for one repository. See README for the EventBridge input."""
import hashlib
import hmac
import json
import os
from datetime import datetime, timedelta, timezone
from urllib.error import URLError
from urllib.request import Request, urlopen


def collect(settings, cloudwatch, now):
    reading = {
        "repo": settings["repo"],
        "observed": int(now.timestamp()),
        "check": None,
        "alarms": [],
        "metrics": [],
    }
    if url := settings.get("health_url"):
        if not url.startswith("https://"):
            raise ValueError("Expected an HTTPS health endpoint")
        try:
            with urlopen(url, timeout=5) as response:
                reading["check"] = 200 <= response.status < 300
        except (URLError, TimeoutError):
            reading["check"] = False

    if names := settings.get("alarms"):
        result = cloudwatch.describe_alarms(AlarmNames=names, AlarmTypes=["MetricAlarm", "CompositeAlarm"])
        states = {
            alarm["AlarmName"]: alarm["StateValue"]
            for kind in ("MetricAlarms", "CompositeAlarms")
            for alarm in result.get(kind, [])
        }
        reading["alarms"] = [{"name": n, "state": states.get(n, "UNKNOWN")} for n in names]

    for metric in settings.get("metrics", []):
        points = cloudwatch.get_metric_statistics(
            Namespace=metric["namespace"],
            MetricName=metric["name"],
            Dimensions=[{"Name": k, "Value": v} for k, v in metric["dimensions"].items()],
            StartTime=now - timedelta(minutes=10),
            EndTime=now,
            Period=60,
            Statistics=["Average"],
        )["Datapoints"]
        latest = max(points, key=lambda p: p["Timestamp"], default={})
        reading["metrics"].append({
            "name": metric.get("label", metric["name"]),
            "value": latest.get("Average"),
            "unit": latest.get("Unit", "None"),
        })
    return reading


def handler(event, context):
    import boto3

    reading = collect(event, boto3.client("cloudwatch"), datetime.now(timezone.utc))
    data = json.dumps(reading, allow_nan=False).encode()
    signature = hmac.new(os.environ["DAI_HEALTH_SECRET"].encode(), data, hashlib.sha256)
    endpoint = os.environ["DAI_URL"].rstrip("/")
    if not endpoint.startswith("https://"):
        raise ValueError("Expected an HTTPS Dai endpoint")
    request = Request(endpoint + "/api/health/readings", data=data, headers={
        "Content-Type": "application/json",
        "X-Hub-Signature-256": "sha256=" + signature.hexdigest(),
    })
    with urlopen(request, timeout=10) as response:
        return response.status
