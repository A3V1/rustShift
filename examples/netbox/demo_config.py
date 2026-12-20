"""Local-only NetBox settings. The runner creates fresh secrets for every run."""
import os

ALLOWED_HOSTS = ["127.0.0.1"]
SECRET_KEY = os.environ["NB_SECRET"]
DATABASES = {
    "default": {
        "ENGINE": "django.db.backends.postgresql",
        "HOST": "127.0.0.1",
        "PORT": 15432,
        "NAME": "postgres",
        "USER": "postgres",
        "PASSWORD": os.environ["NB_DB_PASSWORD"],
    }
}
REDIS = {
    name: {
        "HOST": "127.0.0.1", "PORT": 16379, "DATABASE": index,
        "PASSWORD": os.environ["NB_REDIS_PASSWORD"],
    }
    for index, name in enumerate(("tasks", "caching"))
}
LOGIN_REQUIRED = False
EXEMPT_VIEW_PERMISSIONS = ["dcim.site", "dcim.region"]
if os.getenv("NB_CONTAINER"):
    DATABASES["default"].update(HOST="db", PORT=5432)
    for cache in REDIS.values():
        cache.update(HOST="cache", PORT=6379)
