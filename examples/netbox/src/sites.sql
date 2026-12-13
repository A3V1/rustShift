-- Select the page first. Resolve related records only for sites on that page.
WITH filtered AS (
    SELECT s.* FROM dcim_site s
    WHERE ($1::text IS NULL OR s.status = $1)
      AND ($5::bigint IS NULL OR s.id = $5)
      AND ($2::text IS NULL OR EXISTS (
          SELECT FROM unnest(ARRAY[s.name, s.facility, s.description,
                  s.physical_address, s.shipping_address, s.comments]) field
          WHERE strpos(lower(field), lower($2)) > 0
      ) OR EXISTS (
          SELECT FROM dcim_site_asns sa JOIN ipam_asn a ON a.id = sa.asn_id
          WHERE sa.site_id = s.id AND a.asn::text = trim($2)
      ))
), page AS (
    SELECT * FROM filtered
    ORDER BY CASE WHEN $6 THEN name END DESC, name, id
    LIMIT $3 OFFSET $4
), sites AS (
    SELECT s.name, s.id, jsonb_build_object(
        'id', s.id, 'name', s.name, 'display', s.name, 'slug', s.slug,
        'url', $7::text || '/api/dcim/sites/' || s.id || '/',
        'display_url', $7::text || '/dcim/sites/' || s.id || '/',
        'status', jsonb_build_object('value',s.status,'label',initcap(s.status)),
        'facility', s.facility, 'time_zone', nullif(s.time_zone, ''),
        'description', s.description, 'comments', s.comments,
        'physical_address', s.physical_address, 'shipping_address', s.shipping_address,
        'latitude', s.latitude, 'longitude', s.longitude,
        'created', to_char(s.created AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.US"Z"'),
        'last_updated', to_char(s.last_updated AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.US"Z"'),
        'custom_fields', s.custom_field_data,
        -- Nested region and group objects have no site_count annotation.
        -- NetBox 4.4.10 uses the serializer default of zero in this context.
        'region', CASE WHEN r.id IS NOT NULL THEN jsonb_build_object(
            'id', r.id, 'url', $7::text || '/api/dcim/regions/' || r.id || '/',
            'name',r.name,'display',r.name,'slug',r.slug,'description',r.description,
            '_depth',r.level,'site_count',0) END,
        'group', CASE WHEN g.id IS NOT NULL THEN jsonb_build_object(
            'id', g.id, 'url', $7::text || '/api/dcim/site-groups/' || g.id || '/',
            'name',g.name,'display',g.name,'slug',g.slug,'description',g.description,
            '_depth',g.level,'site_count',0) END,
        'tenant', CASE WHEN t.id IS NOT NULL THEN jsonb_build_object(
            'id',t.id,'url',$7::text || '/api/tenancy/tenants/' || t.id || '/',
            'display',t.name,'name',t.name,'slug',t.slug,'description',t.description) END,
        'tags', COALESCE((SELECT jsonb_agg(jsonb_build_object(
            'id',tag.id,'url',$7::text || '/api/extras/tags/' || tag.id || '/',
            'display',tag.name,'name',tag.name,'slug',tag.slug,'color',tag.color,
            'display_url',$7::text || '/extras/tags/' || tag.id || '/') ORDER BY tag.name)
            FROM extras_taggeditem ti JOIN extras_tag tag ON tag.id=ti.tag_id
            WHERE ti.content_type_id=ct.id AND ti.object_id=s.id), '[]'),
        'asns', COALESCE((SELECT jsonb_agg(jsonb_build_object(
            'id',a.id,'url',$7::text || '/api/ipam/asns/' || a.id || '/',
            'display','AS' || a.asn,'asn',a.asn,'description',a.description) ORDER BY a.asn)
            FROM dcim_site_asns sa JOIN ipam_asn a ON a.id=sa.asn_id
            WHERE sa.site_id=s.id), '[]'),
        'circuit_count',(SELECT count(*) FROM circuits_circuittermination WHERE _site_id=s.id),
        'device_count',(SELECT count(*) FROM dcim_device WHERE site_id=s.id),
        'prefix_count',(SELECT count(*) FROM ipam_prefix WHERE scope_type_id=ct.id AND scope_id=s.id),
        'rack_count',(SELECT count(*) FROM dcim_rack WHERE site_id=s.id),
        'virtualmachine_count',(SELECT count(*) FROM virtualization_virtualmachine WHERE site_id=s.id),
        'vlan_count',(SELECT count(*) FROM ipam_vlan WHERE site_id=s.id)
    ) AS body
    FROM page s
    JOIN django_content_type ct ON ct.app_label='dcim' AND ct.model='site'
    LEFT JOIN dcim_region r ON r.id=s.region_id
    LEFT JOIN dcim_sitegroup g ON g.id=s.group_id
    LEFT JOIN tenancy_tenant t ON t.id=s.tenant_id
)
SELECT (SELECT count(*) FROM filtered),
    COALESCE(jsonb_agg(body ORDER BY CASE WHEN $6 THEN name END DESC, name, id), '[]')
FROM sites
