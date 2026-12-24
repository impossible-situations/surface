# {product.name}

{product.maker}

**{product.price}**<group if="product.was.above(product.price)">, was {product.was}</group>

<group if="product.stock == 'in'">In stock.</group><group if="product.stock == 'low'">Only a few left.</group><group if="product.stock == 'out'">Sold out.</group>

{product.about}

<group each="s in product.sizes">- {s}
</group>
<group each="f in product.facts">- {f.name}: {f.value}
</group>
<group each="r in reviews">> {r.said}
> {r.who}, {r.at.date()}

</group>
<group each="o in others">- [{o.name}](/shop/{o.id}), {o.price}
</group>
