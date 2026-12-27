import { brandFile, openBrands, useBrands, useCreateBrand } from "../../kernel/bridge/brands";

/** Settings → Brands (D-098): the brands, each opened in the main window's editor (it needs the
 *  room for its live page). */
export default function BrandsPanel() {
  const brands = useBrands();
  const create = useCreateBrand();
  return (
    <>
      <div className="group">
        {brands.data?.map((b) => (
          <div key={b.id} className="groupRow">
            <div className="rowText">
              <p className="rowLabel">
                {brandFile(b, b.tokens.logo) && <img src={brandFile(b, b.tokens.logo)!} alt="" style={{ height: 18, maxWidth: 72, objectFit: "contain", marginRight: 8, verticalAlign: "middle" }} />}
                {b.name}
                {b.is_default && <span className="chip" style={{ marginLeft: 8 }}>Default</span>}
              </p>
              <p className="rowHint">
                {b.organisation || b.name} · {b.entities === 1 ? "1 entity" : `${b.entities} entities`}
              </p>
            </div>
            <div className="rowControl">
              <button type="button" className="btn btnSecondary btnCompact" onClick={() => void openBrands()}>
                Edit…
              </button>
            </div>
          </div>
        ))}
      </div>
      <div className="groupRow" style={{ paddingInline: 0 }}>
        <button type="button" className="btn btnSecondary btnCompact" disabled={create.isPending} onClick={() => create.mutate(`Brand ${(brands.data?.length ?? 0) + 1}`, { onSuccess: () => void openBrands() })}>
          New brand
        </button>
      </div>
      <p className="fieldHint">Logo, colours, fonts, header, footer and signature are edited beside a live page in the main window.</p>
      {create.error && <p className="formError">{create.error.message}</p>}
    </>
  );
}
