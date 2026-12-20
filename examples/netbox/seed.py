"""Run via manage.py shell against the disposable database only."""
import os
from django.db import connection, transaction
from dcim.models import Region, Site, SiteGroup
from tenancy.models import Tenant
from ipam.models import ASN, RIR, Prefix
from extras.models import Tag
from psycopg import sql

with transaction.atomic():
    if Site.objects.exists() or Region.objects.exists():
        raise RuntimeError("Expected a fresh NetBox instance")
    europe = Region.objects.create(name="Europe", slug="europe")
    asia = Region.objects.create(name="Asia", slug="asia")
    for name, status, region in [
        ("London West", "planned", europe),
        ("Delhi", "active", asia),
        ("Amsterdam", "active", europe),
        ("Singapore", "active", asia),
        ("London East", "active", europe),
        ("Unassigned", "retired", None),
    ]:
        Site.objects.create(name=name, slug=name.lower().replace(" ", "-"),
                            status=status, region=region)
    size = int(os.getenv("NB_SITE_COUNT", "6"))
    if not 6 <= size <= 100000:
        raise ValueError("Choose 6 to 100000 sites")
    Site.objects.bulk_create([
        Site(name=f"Warehouse {i:06}", slug=f"warehouse-{i:06}", status="active",
             region=europe if i % 2 else asia) for i in range(7, size + 1)
    ], batch_size=500)
    site = Site.objects.get(slug="london-west")
    site.group = SiteGroup.objects.create(name="Metro", slug="metro")
    site.tenant = Tenant.objects.create(name="Example Labs", slug="example-labs")
    site.facility = "LON-01"
    site.description = "Western campus"
    site.physical_address = "London"
    site.latitude, site.longitude = "51.507400", "-0.127800"
    site.time_zone = "Europe/London"
    site.save()
    site.tags.add(Tag.objects.create(name="Pilot", slug="pilot", color="abcdef"))
    rir = RIR.objects.create(name="Example", slug="example")
    site.asns.add(ASN.objects.create(asn=64512, rir=rir))
    Prefix.objects.create(prefix="192.0.2.0/24", scope=site)
    with connection.cursor() as cursor:
        cursor.execute(sql.SQL("CREATE ROLE sites_reader LOGIN PASSWORD {}").format(
            sql.Literal(os.environ["NB_READER_PASSWORD"])
        ))
        cursor.execute("""
            GRANT SELECT ON dcim_site, dcim_region, dcim_sitegroup, tenancy_tenant,
                dcim_site_asns, ipam_asn, extras_taggeditem, extras_tag, django_content_type,
                circuits_circuittermination, dcim_device, ipam_prefix, dcim_rack,
                virtualization_virtualmachine, ipam_vlan TO sites_reader
        """)
