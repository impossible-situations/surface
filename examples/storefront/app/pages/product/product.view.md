# {name}

**{price}**. <group if="stock == 'in'">In stock.</group><group if="stock == 'low'">Only a few left.</group><group if="stock == 'out'">Sold out.</group>

{about}

<group each="f in finishes">- [{f.label}]({f.href})
</group><group each="s in sizes">- [{s.label}]({s.href})
</group>
<group each="f in facts">- {f.name}: {f.value}
</group>
<group each="o in others">- [{o.name}]({o.href}), from {o.from}
</group>
